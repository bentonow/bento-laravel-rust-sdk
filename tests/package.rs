#![allow(missing_docs)]

use bento_laravel::signed::validate_signature;
use bento_laravel::{
    BentoServiceProvider, Broadcast, Command, CommandData, Error, Event, Options, SequenceEmail,
    Subscriber, ValidateEmail,
};
use laravel::foundation::ApplicationBuilder;
use laravel::http::client;
use laravel::mail::{self, Attachment, Message};
use laravel::testing::prelude::*;
use serde_json::{Map, Value, json};

const API: &str = "https://app.bentonow.com/api/v1";

fn configure() -> ApplicationBuilder {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(BentoServiceProvider);
        })
        .with_envs([
            ("MAIL_MAILER", "bento"),
            ("MAIL_FROM_ADDRESS", "author@example.com"),
            ("MAIL_FROM_NAME", "Acme"),
            ("BENTO_PUBLISHABLE_KEY", "pk_test"),
            ("BENTO_SECRET_KEY", "sk_test"),
            ("BENTO_SITE_UUID", "site123"),
        ])
        .with_routing(|routing, _| {
            routing.routes(|route| {
                route
                    .get("/unsubscribe/{user}", unsubscribe)
                    .middleware(validate_signature());
            });
        })
}

async fn unsubscribe() -> &'static str {
    "unsubscribed"
}

fn create() -> Application {
    configure().create()
}

fn without_secret() -> Application {
    configure().with_envs([("BENTO_SECRET_KEY", "")]).create()
}

fn welcome() -> Message {
    Message::new()
        .subject("Welcome")
        .html("<p>Thanks for signing up.</p>")
        .text("Thanks for signing up.")
}

fn accepted(count: u64) -> Value {
    json!({ "results": count, "failed": 0 })
}

#[laravel::test(app = create)]
async fn the_mailer_posts_one_entry_per_recipient(_app: Application) {
    let http = client::fake()
        .prevent_stray_requests()
        .with("*/batch/emails*", accepted(3));

    mail::to(["one@example.com", "two@example.com"])
        .cc("cc@example.com")
        .bcc("archive@example.com")
        .send(
            welcome()
                .reply_to(("support@example.com", "Support"))
                .with(Options::new().personalization("name", "John").layout("42")),
        )
        .await
        .unwrap();

    http.assert_sent_count(1);
    let request = &http.sent()[0];
    assert_eq!(
        request.url(),
        format!("{API}/batch/emails?site_uuid=site123")
    );
    // Basic auth with the publishable key and the secret key.
    assert!(request.has_header("authorization", "Basic cGtfdGVzdDpza190ZXN0"));
    assert!(request.has_header("user-agent", "bento-laravel-rust-site123"));
    let entry = |to: &str| {
        json!({
            "to": to,
            "from": "author@example.com",
            "subject": "Welcome",
            "html_body": "<p>Thanks for signing up.</p>",
            "transactional": true,
            "reply_to": "support@example.com",
            "layout_id": "42",
            "personalizations": { "name": "John" },
        })
    };
    let mut first = entry("one@example.com");
    first["cc"] = "cc@example.com".into();
    assert_eq!(
        request.data(),
        json!({ "emails": [first, entry("two@example.com"), entry("archive@example.com")] })
    );
}

#[laravel::test(app = create)]
async fn a_text_only_email_sends_the_text_and_marketing_is_not_transactional(_app: Application) {
    let http = client::fake().with("*", accepted(1));

    mail::to("one@example.com")
        .send(
            Message::new()
                .subject("Hi")
                .text("Plain")
                .with(Options::new().marketing()),
        )
        .await
        .unwrap();

    assert_eq!(
        http.sent()[0].data(),
        json!({ "emails": [{
            "to": "one@example.com",
            "from": "author@example.com",
            "subject": "Hi",
            "text_body": "Plain",
            "transactional": false,
        }] })
    );
}

#[laravel::test(app = create)]
async fn attachments_fail_before_any_request(_app: Application) {
    let http = client::fake();

    let error = mail::to("one@example.com")
        .send(welcome().attach(Attachment::from_bytes("pdf", "invoice.pdf")))
        .await
        .unwrap_err();

    assert!(error.to_string().contains("attachments"), "{error}");
    http.assert_nothing_sent();
}

#[laravel::test(app = create)]
async fn a_refused_email_carries_bentos_error(_app: Application) {
    let _http = client::fake().with(
        "*",
        client::response()
            .status(403)
            .json(json!({ "error": "Author not authorized to send on this account" })),
    );

    let error = mail::to("one@example.com")
        .send(welcome())
        .await
        .unwrap_err();

    let Some(Error::Api(api)) = error.downcast_ref::<Error>() else {
        panic!("expected an API error, got {error:?}");
    };
    assert_eq!(api.status, 403);
    assert_eq!(api.message, "Author not authorized to send on this account");
    // The queue reads the response in the error's chain to decide whether to retry.
    assert!(error.chain().any(|source| {
        source
            .downcast_ref::<client::Error>()
            .and_then(client::Error::response)
            .is_some_and(|response| response.status() == 403)
    }));
}

#[laravel::test(app = create)]
async fn an_email_bento_does_not_queue_fails(_app: Application) {
    let _http = client::fake().with("*", json!({ "results": 0, "failed": 1 }));

    let error = mail::to("one@example.com")
        .send(welcome())
        .await
        .unwrap_err();

    assert!(
        error
            .to_string()
            .contains("queued 0 of the email's 1 copies"),
        "{error}"
    );
}

#[laravel::test(app = without_secret)]
async fn a_missing_key_fails_before_any_request(_app: Application) {
    let http = client::fake();

    let error = mail::to("one@example.com")
        .send(welcome())
        .await
        .unwrap_err();

    assert!(error.to_string().contains("BENTO_SECRET_KEY"), "{error}");
    http.assert_nothing_sent();
}

#[laravel::test(app = create)]
async fn events_and_their_shortcuts_post_to_batch_events(_app: Application) {
    let http = client::fake().with("*", accepted(1));
    let bento = bento_laravel::client().await.unwrap();
    let mut fields = Map::new();
    fields.insert("plan".into(), "pro".into());

    bento
        .track(
            Event::new("$completed_onboarding", "user@example.com")
                .field("first_name", "John")
                .details(json!({ "step": "final" })),
        )
        .await
        .unwrap();
    bento
        .tag_subscriber("user@example.com", "vip")
        .await
        .unwrap();
    bento.remove_tag("user@example.com", "vip").await.unwrap();
    bento
        .add_subscriber("user@example.com", fields.clone())
        .await
        .unwrap();
    bento.remove_subscriber("user@example.com").await.unwrap();
    bento
        .update_fields("user@example.com", fields)
        .await
        .unwrap();
    bento
        .track_purchase(
            "user@example.com",
            json!({ "unique": { "key": "order-123" } }),
        )
        .await
        .unwrap();

    let sent = http.sent();
    assert!(sent.iter().all(|request| {
        request.method() == "POST"
            && request.url() == format!("{API}/batch/events?site_uuid=site123")
    }));
    let events: Vec<Value> = sent
        .iter()
        .map(|request| request.data()["events"][0].clone())
        .collect();
    assert_eq!(
        events,
        [
            json!({ "type": "$completed_onboarding", "email": "user@example.com", "fields": { "first_name": "John" }, "details": { "step": "final" } }),
            json!({ "type": "$tag", "email": "user@example.com", "details": { "tag": "vip" } }),
            json!({ "type": "$remove_tag", "email": "user@example.com", "details": { "tag": "vip" } }),
            json!({ "type": "$subscribe", "email": "user@example.com", "fields": { "plan": "pro" } }),
            json!({ "type": "$unsubscribe", "email": "user@example.com" }),
            json!({ "type": "$update_fields", "email": "user@example.com", "fields": { "plan": "pro" } }),
            json!({ "type": "$purchase", "email": "user@example.com", "details": { "unique": { "key": "order-123" } } }),
        ]
    );
}

#[laravel::test(app = create)]
async fn upsert_imports_then_finds_the_subscriber(_app: Application) {
    let http = client::fake()
        .with("*/batch/subscribers*", accepted(1))
        .with("*/fetch/subscribers*", json!({ "data": { "id": "1" } }));
    let bento = bento_laravel::client().await.unwrap();

    let found = bento
        .upsert_subscriber(
            Subscriber::new("user@example.com")
                .first_name("John")
                .last_name("Doe")
                .tag("lead")
                .tag("mql")
                .remove_tag("customers")
                .field("role", "ceo"),
        )
        .await
        .unwrap();

    assert_eq!(found["data"]["id"], "1");
    let sent = http.sent();
    assert_eq!(
        sent[0].data(),
        json!({ "subscribers": [{
            "email": "user@example.com",
            "first_name": "John",
            "last_name": "Doe",
            "tags": "lead,mql",
            "remove_tags": "customers",
            "role": "ceo",
        }] })
    );
    assert_eq!(sent[1].method(), "GET");
    assert_eq!(
        sent[1].url(),
        format!("{API}/fetch/subscribers?site_uuid=site123&email=user%40example.com")
    );
}

#[laravel::test(app = create)]
async fn an_upsert_that_imports_nothing_fails(_app: Application) {
    let http = client::fake().with("*", json!({ "results": 0 }));
    let bento = bento_laravel::client().await.unwrap();

    let error = bento
        .upsert_subscriber(Subscriber::new("user@example.com"))
        .await
        .unwrap_err();

    assert!(matches!(error, Error::Rejected(message) if message.contains("user@example.com")));
    http.assert_sent_count(1);
}

#[laravel::test(app = create)]
async fn every_other_method_calls_its_endpoint(_app: Application) {
    let http = client::fake().with("*", json!({}));
    let bento = bento_laravel::client().await.unwrap();

    bento.create_subscriber("user@example.com").await.unwrap();
    bento
        .subscriber_command(&[CommandData::new(
            Command::RemoveTag,
            "user@example.com",
            "trial",
        )])
        .await
        .unwrap();
    bento.get_tags().await.unwrap();
    bento.create_tag("vip").await.unwrap();
    bento.get_fields().await.unwrap();
    bento.create_field("last_name").await.unwrap();
    bento.get_broadcasts().await.unwrap();
    bento
        .create_broadcasts(&[Broadcast::new("Campaign", "Hello", "<p>Hi</p>")
            .from("author@example.com", Some("John"))
            .inclusive_tags("lead")
            .batch_size_per_hour(1500)])
        .await
        .unwrap();
    bento.get_sequences(Some(2)).await.unwrap();
    bento
        .create_sequence_email(
            "seq1",
            &SequenceEmail::new("Day 1", "<p>Hi</p>").delay("days", 1),
        )
        .await
        .unwrap();
    bento.get_workflows(None).await.unwrap();
    bento.get_email_template(123).await.unwrap();
    bento
        .update_email_template(123, Some("New subject"), None)
        .await
        .unwrap();
    bento.get_form_responses("form1").await.unwrap();
    bento.get_site_stats().await.unwrap();
    bento.get_segment_stats("seg1").await.unwrap();
    bento.get_report_stats("rep1").await.unwrap();
    bento
        .get_blacklist_status(None, Some("1.1.1.1"))
        .await
        .unwrap();
    bento
        .validate_email(&ValidateEmail::new("user@example.com").name("John Snow"))
        .await
        .unwrap();
    bento
        .get_content_moderation("Its just so fluffy!")
        .await
        .unwrap();
    bento.get_gender("John Doe").await.unwrap();
    bento.geolocate_ip("1.1.1.1").await.unwrap();

    let calls: Vec<(String, String, Value)> = http
        .sent()
        .iter()
        .map(|request| {
            let url = request
                .url()
                .replace(API, "")
                .replace("?site_uuid=site123", "")
                .replace("&", "?");
            (request.method().to_string(), url, request.data())
        })
        .collect();
    let expected = [
        (
            "POST",
            "/fetch/subscribers",
            json!({ "subscriber": { "email": "user@example.com" } }),
        ),
        (
            "POST",
            "/fetch/commands",
            json!({ "command": [{ "command": "remove_tag", "email": "user@example.com", "query": "trial" }] }),
        ),
        ("GET", "/fetch/tags", Value::Null),
        ("POST", "/fetch/tags", json!({ "tag": { "name": "vip" } })),
        ("GET", "/fetch/fields", Value::Null),
        (
            "POST",
            "/fetch/fields",
            json!({ "field": { "key": "last_name" } }),
        ),
        ("GET", "/fetch/broadcasts", Value::Null),
        (
            "POST",
            "/batch/broadcasts",
            json!({ "broadcasts": [{
            "name": "Campaign", "subject": "Hello", "content": "<p>Hi</p>", "type": "plain",
            "from": { "email": "author@example.com", "name": "John" },
            "inclusive_tags": "lead", "batch_size_per_hour": 1500,
        }] }),
        ),
        ("GET", "/fetch/sequences?page=2", Value::Null),
        (
            "POST",
            "/fetch/sequences/seq1/emails/templates",
            json!({ "email_template": {
            "subject": "Day 1", "html": "<p>Hi</p>", "delay_interval": "days", "delay_interval_count": 1,
        } }),
        ),
        ("GET", "/fetch/workflows", Value::Null),
        ("GET", "/fetch/emails/templates/123", Value::Null),
        (
            "PATCH",
            "/fetch/emails/templates/123",
            json!({ "email_template": { "subject": "New subject" } }),
        ),
        ("GET", "/fetch/responses?id=form1", Value::Null),
        ("GET", "/stats/site", Value::Null),
        ("GET", "/stats/segment?segment_id=seg1", Value::Null),
        ("GET", "/stats/report?report_id=rep1", Value::Null),
        (
            "GET",
            "/experimental/blacklist.json?ip=1.1.1.1",
            Value::Null,
        ),
        (
            "POST",
            "/experimental/validation",
            json!({ "email": "user@example.com", "name": "John Snow" }),
        ),
        (
            "POST",
            "/experimental/content_moderation",
            json!({ "content": "Its just so fluffy!" }),
        ),
        (
            "POST",
            "/experimental/gender",
            json!({ "name": "John Doe" }),
        ),
        ("GET", "/experimental/geolocation?ip=1.1.1.1", Value::Null),
    ];
    assert_eq!(calls.len(), expected.len());
    for (call, (method, url, body)) in calls.iter().zip(expected) {
        assert_eq!((call.0.as_str(), call.1.as_str()), (method, url));
        if !body.is_null() {
            assert_eq!(call.2, body, "{method} {url}");
        }
    }
}

#[laravel::test(app = create)]
async fn signed_urls_survive_bentos_tracking_parameters(app: Application) {
    let url = laravel::url::signed_route(unsubscribe, 1).unwrap();
    let path = url
        .split_once("://")
        .and_then(|(_, rest)| rest.split_once('/'))
        .map(|(_, path)| format!("/{path}"))
        .unwrap();

    app.get(&path).await.assert_ok();
    app.get(format!(
        "{path}&utm_source=bento&utm_medium=email&utm_campaign=broadcast&bento_uuid=abc"
    ))
    .await
    .assert_ok();
    app.get(format!("{path}&other=1")).await.assert_status(403);
    app.get("/unsubscribe/1").await.assert_status(403);
}

#[laravel::test(app = create)]
async fn the_test_command_sends_a_test_email(app: Application) {
    let http = client::fake().with("*", accepted(1));

    app.command("bento:test --to you@example.com")
        .await
        .assert_successful();

    let entry = &http.sent()[0].data()["emails"][0];
    assert_eq!(entry["to"], "you@example.com");
    assert_eq!(entry["subject"], "Bento Test Email");
}
