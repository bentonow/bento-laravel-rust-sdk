use std::fmt;
use std::time::Duration;

use laravel::config::Env;

/// The name of the mail driver, and of the mailer the service provider adds.
pub const DRIVER: &str = "bento";

/// The Bento API's base URL.
pub const DEFAULT_BASE_URL: &str = "https://app.bentonow.com";

/// The Bento config section: your site's keys.
///
/// The [service provider](crate::BentoServiceProvider) reads it from the environment:
///
/// | Field | Variable | Default |
/// | --- | --- | --- |
/// | `publishable_key` | `BENTO_PUBLISHABLE_KEY` | None |
/// | `secret_key` | `BENTO_SECRET_KEY` | None |
/// | `site_uuid` | `BENTO_SITE_UUID` | None |
/// | `timeout` | `BENTO_TIMEOUT`, in seconds | 30 seconds |
/// | `base_url` | `BENTO_BASE_URL` | `https://app.bentonow.com` |
///
/// To change it in code, edit the section in the application's config callback:
///
/// ```
/// use std::time::Duration;
///
/// use bento_laravel::{BentoConfig, BentoServiceProvider};
/// use laravel::Application;
///
/// Application::configure()
///     .with_providers(|providers| {
///         providers.add(BentoServiceProvider);
///     })
///     .with_config(|config, _| {
///         config.section_mut::<BentoConfig>().timeout = Duration::from_secs(10);
///     });
/// ```
#[derive(Clone)]
#[non_exhaustive]
pub struct BentoConfig {
    /// The publishable key, sent as the basic auth username.
    pub publishable_key: Option<String>,
    /// The secret key, sent as the basic auth password.
    pub secret_key: Option<String>,
    /// The site UUID, sent with every request.
    pub site_uuid: Option<String>,
    /// The API's base URL, without a trailing path.
    pub base_url: String,
    /// How long one API request may take, including reading the response.
    pub timeout: Duration,
}

impl Default for BentoConfig {
    fn default() -> Self {
        Self {
            publishable_key: None,
            secret_key: None,
            site_uuid: None,
            base_url: DEFAULT_BASE_URL.to_owned(),
            timeout: Duration::from_secs(30),
        }
    }
}

impl BentoConfig {
    /// Reads the section from the environment, starting from its defaults. Empty values count
    /// as not set.
    #[must_use]
    pub fn from_env(env: &Env) -> Self {
        let defaults = Self::default();
        Self {
            publishable_key: value(env, "BENTO_PUBLISHABLE_KEY"),
            secret_key: value(env, "BENTO_SECRET_KEY"),
            site_uuid: value(env, "BENTO_SITE_UUID"),
            base_url: value(env, "BENTO_BASE_URL").unwrap_or(defaults.base_url),
            timeout: env
                .get::<f64>("BENTO_TIMEOUT")
                .and_then(|seconds| Duration::try_from_secs_f64(seconds).ok())
                .unwrap_or(defaults.timeout),
        }
    }
}

impl fmt::Debug for BentoConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BentoConfig")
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

/// A variable's trimmed value, or `None` when it is unset or empty.
fn value(env: &Env, key: &str) -> Option<String> {
    env.get::<String>(key)
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}
