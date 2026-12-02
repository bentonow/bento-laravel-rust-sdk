use laravel::mail::TransportOption;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// Bento options for one email, added with [`Message::with`](laravel::mail::Message::with).
///
/// ```
/// use bento_laravel::Options;
/// use laravel::mail::Message;
///
/// let message = Message::new()
///     .subject("Reset your password, {{ name }}")
///     .html("<p><a href=\"{{ link }}\">Choose a new password</a></p>")
///     .with(
///         Options::new()
///             .personalization("name", "John")
///             .personalization("link", "https://example.com/reset/abc"),
///     );
/// ```
///
/// The options are stored with the email, so they survive the queue. Other transports ignore
/// them. A message holds one `Options`: adding it again replaces the earlier one.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Options {
    /// Values for the Liquid tags in the subject and body, such as `{{ link }}`.
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub personalizations: Map<String, Value>,
    /// The Bento layout that wraps the body.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout_id: Option<String>,
    /// `true` to send the email as marketing: unsubscribed recipients are skipped.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub marketing: bool,
}

impl Options {
    /// No options.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets a value for a Liquid tag in the subject or body.
    #[must_use]
    pub fn personalization(mut self, key: impl Into<String>, value: impl Into<Value>) -> Self {
        self.personalizations.insert(key.into(), value.into());
        self
    }

    /// Wraps the body in this Bento layout.
    #[must_use]
    pub fn layout(mut self, layout_id: impl Into<String>) -> Self {
        self.layout_id = Some(layout_id.into());
        self
    }

    /// Sends the email as marketing instead of transactional, so Bento skips recipients who have
    /// unsubscribed.
    #[must_use]
    pub fn marketing(mut self) -> Self {
        self.marketing = true;
        self
    }
}

impl TransportOption for Options {
    const NAME: &'static str = "bento.options";
}
