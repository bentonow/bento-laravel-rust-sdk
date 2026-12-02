use std::fmt;
use std::sync::LazyLock;
use std::time::Duration;

use laravel::http::Method;
use laravel::http::client::{Client, reqwest};
use serde_json::{Map, Value, json};

use crate::{
    ApiError, BentoConfig, Broadcast, CommandData, Error, Event, SequenceEmail, Subscriber,
    ValidateEmail,
};

/// Follows no redirects, so your keys only ever reach Bento, and never retries on its own, so a
/// queued email's tries are the only ones.
static HTTP: LazyLock<Client> = LazyLock::new(|| {
    Client::new().configure_transport(|transport| {
        transport
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
    })
});

/// A Bento API client that sends its requests with Laravel's HTTP client.
///
/// The service provider registers one as a singleton. Inject it in a handler:
///
/// ```
/// use bento_laravel::{Bento, Event};
/// use laravel::container::Inject;
///
/// async fn finish_onboarding(bento: Inject<Bento>) -> laravel::Result<()> {
///     bento
///         .track_events(&[Event::new("$completed_onboarding", "user@example.com").field("first_name", "John")])
///         .await?;
///
///     Ok(())
/// }
/// ```
///
/// Every method returns the JSON body of Bento's answer.
#[derive(Clone)]
pub struct Bento {
    publishable_key: Option<String>,
    secret_key: Option<String>,
    site_uuid: Option<String>,
    base_url: String,
    timeout: Duration,
}

impl Bento {
    /// A client for this config, without contacting Bento.
    #[must_use]
    pub fn new(config: &BentoConfig) -> Self {
        Self {
            publishable_key: config.publishable_key.clone(),
            secret_key: config.secret_key.clone(),
            site_uuid: config.site_uuid.clone(),
            base_url: config.base_url.trim_end_matches('/').to_owned(),
            timeout: config.timeout,
        }
    }

    // Events

    /// Tracks events. Events trigger automations.
    ///
    /// # Errors
    ///
    /// Fails when the request fails or Bento answers outside `2xx`.
    pub async fn track_events(&self, events: &[Event]) -> Result<Value, Error> {
        self.post("batch/events", &json!({ "events": events }))
            .await
    }

    /// Tracks one custom event, with fields for the subscriber and details for the event.
    ///
    /// # Errors
    ///
    /// Fails when the request fails or Bento answers outside `2xx`.
    pub async fn track(&self, event: Event) -> Result<Value, Error> {
        self.track_events(&[event]).await
    }

    /// Tags a subscriber, which triggers automations.
    ///
    /// # Errors
    ///
    /// Fails when the request fails or Bento answers outside `2xx`.
    pub async fn tag_subscriber(&self, email: &str, tag: &str) -> Result<Value, Error> {
        self.track(Event::new("$tag", email).details(json!({ "tag": tag })))
            .await
    }

    /// Removes a tag from a subscriber, which triggers automations.
    ///
    /// # Errors
    ///
    /// Fails when the request fails or Bento answers outside `2xx`.
    pub async fn remove_tag(&self, email: &str, tag: &str) -> Result<Value, Error> {
        self.track(Event::new("$remove_tag", email).details(json!({ "tag": tag })))
            .await
    }

    /// Subscribes a subscriber, which triggers automations. `fields` sets custom fields.
    ///
    /// # Errors
    ///
    /// Fails when the request fails or Bento answers outside `2xx`.
    pub async fn add_subscriber(
        &self,
        email: &str,
        fields: Map<String, Value>,
    ) -> Result<Value, Error> {
        self.track(with_fields(Event::new("$subscribe", email), fields))
            .await
    }

    /// Unsubscribes a subscriber, which triggers automations.
    ///
    /// # Errors
    ///
    /// Fails when the request fails or Bento answers outside `2xx`.
    pub async fn remove_subscriber(&self, email: &str) -> Result<Value, Error> {
        self.track(Event::new("$unsubscribe", email)).await
    }

    /// Updates custom fields on a subscriber, which triggers automations.
    ///
    /// # Errors
    ///
    /// Fails when the request fails or Bento answers outside `2xx`.
    pub async fn update_fields(
        &self,
        email: &str,
        fields: Map<String, Value>,
    ) -> Result<Value, Error> {
        self.track(with_fields(Event::new("$update_fields", email), fields))
            .await
    }

    /// Tracks a purchase for lifetime value. Amounts are in cents:
    /// `{ "unique": { "key": "order-123" }, "value": { "amount": 9999, "currency": "USD" } }`.
    ///
    /// # Errors
    ///
    /// Fails when the request fails or Bento answers outside `2xx`.
    pub async fn track_purchase(&self, email: &str, details: Value) -> Result<Value, Error> {
        self.track(Event::new("$purchase", email).details(details))
            .await
    }

    // Subscribers

    /// Imports subscribers: creates new ones and updates the rest. Doesn't trigger automations.
    ///
    /// # Errors
    ///
    /// Fails when the request fails or Bento answers outside `2xx`.
    pub async fn import_subscribers(&self, subscribers: &[Subscriber]) -> Result<Value, Error> {
        self.post("batch/subscribers", &json!({ "subscribers": subscribers }))
            .await
    }

    /// Creates or updates one subscriber, then returns the record.
    ///
    /// # Errors
    ///
    /// Fails when a request fails, Bento answers outside `2xx`, or the import accepts nothing.
    pub async fn upsert_subscriber(&self, subscriber: Subscriber) -> Result<Value, Error> {
        let email = serde_json::to_value(&subscriber)
            .ok()
            .and_then(|value| {
                value
                    .get("email")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
            })
            .unwrap_or_default();
        let imported = self.import_subscribers(&[subscriber]).await?;
        if imported.get("results").and_then(Value::as_u64).unwrap_or(0) == 0 {
            return Err(Error::Rejected(format!(
                "Bento didn't import subscriber `{email}`: the import returned 0 results"
            )));
        }

        self.find_subscriber(&email).await
    }

    /// Finds a subscriber by email.
    ///
    /// # Errors
    ///
    /// Fails when the request fails or Bento answers outside `2xx`.
    pub async fn find_subscriber(&self, email: &str) -> Result<Value, Error> {
        self.get("fetch/subscribers", &[("email", email)]).await
    }

    /// Creates a subscriber and queues them for indexing.
    ///
    /// # Errors
    ///
    /// Fails when the request fails or Bento answers outside `2xx`.
    pub async fn create_subscriber(&self, email: &str) -> Result<Value, Error> {
        self.post(
            "fetch/subscribers",
            &json!({ "subscriber": { "email": email } }),
        )
        .await
    }

    /// Runs commands that change subscribers' data.
    ///
    /// # Errors
    ///
    /// Fails when the request fails or Bento answers outside `2xx`.
    pub async fn subscriber_command(&self, commands: &[CommandData]) -> Result<Value, Error> {
        self.post("fetch/commands", &json!({ "command": commands }))
            .await
    }

    // Tags and fields

    /// Lists your tags.
    ///
    /// # Errors
    ///
    /// Fails when the request fails or Bento answers outside `2xx`.
    pub async fn get_tags(&self) -> Result<Value, Error> {
        self.get("fetch/tags", &[]).await
    }

    /// Creates a tag.
    ///
    /// # Errors
    ///
    /// Fails when the request fails or Bento answers outside `2xx`.
    pub async fn create_tag(&self, name: &str) -> Result<Value, Error> {
        self.post("fetch/tags", &json!({ "tag": { "name": name } }))
            .await
    }

    /// Lists your custom fields.
    ///
    /// # Errors
    ///
    /// Fails when the request fails or Bento answers outside `2xx`.
    pub async fn get_fields(&self) -> Result<Value, Error> {
        self.get("fetch/fields", &[]).await
    }

    /// Creates a custom field.
    ///
    /// # Errors
    ///
    /// Fails when the request fails or Bento answers outside `2xx`.
    pub async fn create_field(&self, key: &str) -> Result<Value, Error> {
        self.post("fetch/fields", &json!({ "field": { "key": key } }))
            .await
    }

    // Broadcasts, sequences, workflows, templates, and forms

    /// Lists your broadcasts.
    ///
    /// # Errors
    ///
    /// Fails when the request fails or Bento answers outside `2xx`.
    pub async fn get_broadcasts(&self) -> Result<Value, Error> {
        self.get("fetch/broadcasts", &[]).await
    }

    /// Creates broadcasts.
    ///
    /// # Errors
    ///
    /// Fails when the request fails or Bento answers outside `2xx`.
    pub async fn create_broadcasts(&self, broadcasts: &[Broadcast]) -> Result<Value, Error> {
        self.post("batch/broadcasts", &json!({ "broadcasts": broadcasts }))
            .await
    }

    /// Lists your sequences, a page at a time.
    ///
    /// # Errors
    ///
    /// Fails when the request fails or Bento answers outside `2xx`.
    pub async fn get_sequences(&self, page: Option<u32>) -> Result<Value, Error> {
        self.get_page("fetch/sequences", page).await
    }

    /// Adds an email template to a sequence.
    ///
    /// # Errors
    ///
    /// Fails when the request fails or Bento answers outside `2xx`.
    pub async fn create_sequence_email(
        &self,
        sequence_id: &str,
        email: &SequenceEmail,
    ) -> Result<Value, Error> {
        let path = format!("fetch/sequences/{sequence_id}/emails/templates");

        self.post(&path, &json!({ "email_template": email })).await
    }

    /// Lists your workflows, a page at a time.
    ///
    /// # Errors
    ///
    /// Fails when the request fails or Bento answers outside `2xx`.
    pub async fn get_workflows(&self, page: Option<u32>) -> Result<Value, Error> {
        self.get_page("fetch/workflows", page).await
    }

    /// Gets an email template.
    ///
    /// # Errors
    ///
    /// Fails when the request fails or Bento answers outside `2xx`.
    pub async fn get_email_template(&self, id: u64) -> Result<Value, Error> {
        self.get(&format!("fetch/emails/templates/{id}"), &[]).await
    }

    /// Updates an email template's subject, HTML, or both. `None` leaves a field as it is.
    ///
    /// # Errors
    ///
    /// Fails when the request fails or Bento answers outside `2xx`.
    pub async fn update_email_template(
        &self,
        id: u64,
        subject: Option<&str>,
        html: Option<&str>,
    ) -> Result<Value, Error> {
        let mut template = Map::new();
        if let Some(subject) = subject {
            template.insert("subject".into(), subject.into());
        }
        if let Some(html) = html {
            template.insert("html".into(), html.into());
        }
        let body = json!({ "email_template": template });

        self.request(
            Method::PATCH,
            &format!("fetch/emails/templates/{id}"),
            &[],
            Some(&body),
        )
        .await
    }

    /// Gets every response to a form.
    ///
    /// # Errors
    ///
    /// Fails when the request fails or Bento answers outside `2xx`.
    pub async fn get_form_responses(&self, form_id: &str) -> Result<Value, Error> {
        self.get("fetch/responses", &[("id", form_id)]).await
    }

    // Stats

    /// Gets your site's stats.
    ///
    /// # Errors
    ///
    /// Fails when the request fails or Bento answers outside `2xx`.
    pub async fn get_site_stats(&self) -> Result<Value, Error> {
        self.get("stats/site", &[]).await
    }

    /// Gets a segment's stats.
    ///
    /// # Errors
    ///
    /// Fails when the request fails or Bento answers outside `2xx`.
    pub async fn get_segment_stats(&self, segment_id: &str) -> Result<Value, Error> {
        self.get("stats/segment", &[("segment_id", segment_id)])
            .await
    }

    /// Gets a report's data.
    ///
    /// # Errors
    ///
    /// Fails when the request fails or Bento answers outside `2xx`.
    pub async fn get_report_stats(&self, report_id: &str) -> Result<Value, Error> {
        self.get("stats/report", &[("report_id", report_id)]).await
    }

    // Utilities

    /// Checks a domain or an IP address against email blacklists.
    ///
    /// # Errors
    ///
    /// Fails when the request fails or Bento answers outside `2xx`.
    pub async fn get_blacklist_status(
        &self,
        domain: Option<&str>,
        ip: Option<&str>,
    ) -> Result<Value, Error> {
        let mut query = Vec::new();
        if let Some(domain) = domain {
            query.push(("domain", domain));
        }
        if let Some(ip) = ip {
            query.push(("ip", ip));
        }

        self.get("experimental/blacklist.json", &query).await
    }

    /// Checks whether an email address looks valid.
    ///
    /// # Errors
    ///
    /// Fails when the request fails or Bento answers outside `2xx`.
    pub async fn validate_email(&self, email: &ValidateEmail) -> Result<Value, Error> {
        let body = serde_json::to_value(email).unwrap_or(Value::Null);

        self.post("experimental/validation", &body).await
    }

    /// Moderates a piece of content.
    ///
    /// # Errors
    ///
    /// Fails when the request fails or Bento answers outside `2xx`.
    pub async fn get_content_moderation(&self, content: &str) -> Result<Value, Error> {
        self.post(
            "experimental/content_moderation",
            &json!({ "content": content }),
        )
        .await
    }

    /// Guesses a gender from a full name, based on US Census data.
    ///
    /// # Errors
    ///
    /// Fails when the request fails or Bento answers outside `2xx`.
    pub async fn get_gender(&self, name: &str) -> Result<Value, Error> {
        self.post("experimental/gender", &json!({ "name": name }))
            .await
    }

    /// Geolocates an IP address.
    ///
    /// # Errors
    ///
    /// Fails when the request fails or Bento answers outside `2xx`.
    pub async fn geolocate_ip(&self, ip: &str) -> Result<Value, Error> {
        self.get("experimental/geolocation", &[("ip", ip)]).await
    }

    // Requests

    /// `GET` a path under `/api/v1`, such as `fetch/tags`, with query parameters.
    ///
    /// # Errors
    ///
    /// Fails when the request fails or Bento answers outside `2xx`.
    pub async fn get(&self, path: &str, query: &[(&str, &str)]) -> Result<Value, Error> {
        self.request(Method::GET, path, query, None).await
    }

    /// `POST` a JSON body to a path under `/api/v1`, such as `batch/events`.
    ///
    /// # Errors
    ///
    /// Fails when the request fails or Bento answers outside `2xx`.
    pub async fn post(&self, path: &str, body: &Value) -> Result<Value, Error> {
        self.request(Method::POST, path, &[], Some(body)).await
    }

    async fn get_page(&self, path: &str, page: Option<u32>) -> Result<Value, Error> {
        match page {
            Some(page) => self.get(path, &[("page", &page.to_string())]).await,
            None => self.get(path, &[]).await,
        }
    }

    async fn request(
        &self,
        method: Method,
        path: &str,
        query: &[(&str, &str)],
        body: Option<&Value>,
    ) -> Result<Value, Error> {
        let publishable_key = required(&self.publishable_key, "BENTO_PUBLISHABLE_KEY")?;
        let secret_key = required(&self.secret_key, "BENTO_SECRET_KEY")?;
        let site_uuid = required(&self.site_uuid, "BENTO_SITE_UUID")?;
        let mut parameters = vec![("site_uuid", site_uuid)];
        parameters.extend_from_slice(query);

        let mut request = HTTP
            .request(
                method,
                format!("{}/api/v1/{}", self.base_url, path.trim_start_matches('/')),
            )
            .basic_auth(publishable_key, secret_key)
            // Names the SDK and the site, as the PHP Laravel SDK does.
            .user_agent(format!("bento-laravel-rust-{site_uuid}"))
            .accept_json()
            .query(parameters)
            .timeout(self.timeout);
        if let Some(body) = body {
            request = request.json(body);
        }

        let response = request.send().await.map_err(Error::Http)?;
        if !response.successful() {
            return Err(ApiError::new(response).into());
        }
        if response.bytes().is_empty() {
            return Ok(Value::Null);
        }

        response.json().map_err(Error::Http)
    }
}

impl fmt::Debug for Bento {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Bento")
            .field("publishable_key", &self.publishable_key)
            .field(
                "secret_key",
                &self.secret_key.as_ref().map(|_| "[redacted]"),
            )
            .field("site_uuid", &self.site_uuid)
            .field("base_url", &self.base_url)
            .field("timeout", &self.timeout)
            .finish()
    }
}

fn required<'a>(value: &'a Option<String>, variable: &'static str) -> Result<&'a str, Error> {
    value.as_deref().ok_or(Error::NotConfigured(variable))
}

fn with_fields(mut event: Event, fields: Map<String, Value>) -> Event {
    for (key, value) in fields {
        event = event.field(key, value);
    }

    event
}
