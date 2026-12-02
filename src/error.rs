use laravel::http::client;
use serde_json::Value;

/// A Bento request that didn't succeed.
///
/// In a handler that returns `laravel::Result`, `?` converts it. From a failed mail send, find it
/// inside the [`laravel::Error`]:
///
/// ```
/// fn describe(error: &laravel::Error) -> Option<String> {
///     let bento_laravel::Error::Api(api) = error.downcast_ref()? else {
///         return None;
///     };
///
///     Some(format!("{} {}", api.status, api.message))
/// }
/// ```
#[derive(Debug, Clone, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// A key or the site UUID is not configured. Holds the variable to set.
    #[error("Bento isn't configured; set `{0}`")]
    NotConfigured(&'static str),
    /// Bento answered with a status outside `2xx`.
    #[error(transparent)]
    Api(Box<ApiError>),
    /// No usable response arrived: the request timed out, the connection failed, or the body
    /// wasn't JSON.
    #[error("the request to Bento failed")]
    Http(#[source] client::Error),
    /// Bento answered `2xx` but did not accept every item, such as an email or a subscriber.
    #[error("{0}")]
    Rejected(String),
}

impl From<ApiError> for Error {
    fn from(error: ApiError) -> Self {
        Self::Api(Box::new(error))
    }
}

/// Bento's answer to a request it refused.
///
/// The HTTP response is the error's [`source`](std::error::Error::source), which is how Laravel's
/// queue tells a rejection from an outage: a queued email fails without another attempt on a 4xx
/// status other than 408, 409, or 429, and retries otherwise.
#[derive(Debug, Clone, thiserror::Error)]
#[error("Bento answered {status}: {message}")]
#[non_exhaustive]
pub struct ApiError {
    /// The HTTP status.
    pub status: u16,
    /// Bento's explanation, such as `Author not authorized to send on this account`.
    pub message: String,
    #[source]
    response: client::Error,
}

impl ApiError {
    pub(crate) fn new(response: client::Response) -> Self {
        let status = response.status().as_u16();
        let body = response.json::<Value>().unwrap_or(Value::Null);
        let message = match body.get("error").and_then(Value::as_str) {
            Some(error) => error.to_owned(),
            None if status == 401 => {
                "authorization failed; check `BENTO_PUBLISHABLE_KEY` and `BENTO_SECRET_KEY`"
                    .to_owned()
            }
            None => response.text().into_owned(),
        };

        Self {
            status,
            message,
            response: client::Error::Status(Box::new(response)),
        }
    }
}
