use laravel::mail::{Address, Email, SentMessage, Transport};
use serde_json::{Map, Value, json};

use crate::{Bento, BentoConfig, Error, Options};

/// The most emails Bento queues from one request.
const BATCH_LIMIT: usize = 100;

/// Sends Laravel email through Bento's `POST /api/v1/batch/emails`.
///
/// The service provider registers it as the `bento` mail driver, so applications rarely create
/// one themselves.
///
/// Bento addresses each email to one subscriber, so every To and BCC recipient gets a copy of
/// their own. CC recipients are copied on the first one.
#[derive(Debug)]
pub struct BentoTransport {
    client: Bento,
}

impl BentoTransport {
    /// A transport for this config, without contacting Bento.
    #[must_use]
    pub fn new(config: &BentoConfig) -> Self {
        Self {
            client: Bento::new(config),
        }
    }
}

impl Transport for BentoTransport {
    async fn send(&self, email: &Email) -> laravel::Result<SentMessage> {
        let emails = payload(email)?;
        let count = emails.len() as u64;

        let answer = self
            .client
            .post("batch/emails", &json!({ "emails": emails }))
            .await
            .map_err(|error| laravel::Error::new(500, error))?;

        let queued = answer.get("results").and_then(Value::as_u64).unwrap_or(0);
        if queued < count {
            return Err(laravel::Error::new(
                500,
                Error::Rejected(format!(
                    "Bento queued {queued} of the email's {count} copies"
                )),
            ));
        }

        // Bento's answer has no message ID.
        Ok(SentMessage::default())
    }
}

/// One entry for `POST /api/v1/batch/emails` per To and BCC recipient.
fn payload(email: &Email) -> laravel::Result<Vec<Value>> {
    if !email.attachments().is_empty() {
        return Err(laravel::Error::msg(
            "Bento's transactional email API doesn't accept attachments; link to the file instead",
        ));
    }
    let recipients: Vec<&Address> = email.to().iter().chain(email.bcc()).collect();
    if recipients.len() > BATCH_LIMIT {
        return Err(laravel::Error::msg(format!(
            "Bento sends an email to at most {BATCH_LIMIT} recipients; this one has {}",
            recipients.len()
        )));
    }

    let options = email.option::<Options>()?.unwrap_or_default();
    let mut shared = Map::new();
    // Bento looks the sender up among your authors by address, and uses the author's name.
    shared.insert("from".into(), email.from().email().into());
    shared.insert("subject".into(), email.subject().into());
    // Bento sends one body: the text when there is one, otherwise the HTML. Laravel email
    // usually has both, so the HTML goes when it exists.
    match (email.html(), email.text()) {
        (Some(html), _) => shared.insert("html_body".into(), html.into()),
        (None, Some(text)) => shared.insert("text_body".into(), text.into()),
        (None, None) => None,
    };
    shared.insert("transactional".into(), (!options.marketing).into());
    if let Some(reply_to) = email.reply_to().first() {
        shared.insert("reply_to".into(), reply_to.email().into());
    }
    if let Some(layout_id) = options.layout_id {
        shared.insert("layout_id".into(), layout_id.into());
    }
    if !options.personalizations.is_empty() {
        shared.insert("personalizations".into(), options.personalizations.into());
    }

    let cc = email
        .cc()
        .iter()
        .map(Address::email)
        .collect::<Vec<_>>()
        .join(",");

    Ok(recipients
        .into_iter()
        .enumerate()
        .map(|(index, recipient)| {
            let mut entry = shared.clone();
            entry.insert("to".into(), recipient.email().into());
            if index == 0 && !cc.is_empty() {
                entry.insert("cc".into(), cc.clone().into());
            }
            entry.into()
        })
        .collect())
}
