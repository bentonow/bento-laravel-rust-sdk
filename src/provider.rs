use laravel::config::mail::MailerConfig;
use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;
use laravel::mail::Drivers;

use crate::{Bento, BentoConfig, BentoTransport, DRIVER};

/// Registers the `bento` mail driver and mailer, the Bento client, and the `bento:test` command.
///
/// ```no_run
/// use std::process::ExitCode;
///
/// use bento_laravel::BentoServiceProvider;
/// use laravel::Application;
///
/// fn main() -> ExitCode {
///     Application::configure()
///         .with_providers(|providers| {
///             providers.add(BentoServiceProvider);
///         })
///         .run()
/// }
/// ```
///
/// The provider:
///
/// - reads the [`BentoConfig`] section from the environment;
/// - adds a mailer named `bento`, so `MAIL_MAILER=bento` sends all email through Bento. It
///   doesn't change the default mailer itself;
/// - registers a [`Bento`] client as a singleton;
/// - adds the `bento:test` command, which sends a test email.
#[derive(Debug, Clone, Copy, Default)]
pub struct BentoServiceProvider;

impl ServiceProvider for BentoServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.set(BentoConfig::from_env(env));
        config.mail.add_mailer(DRIVER, MailerConfig::custom(DRIVER));
    }

    fn register(&self, app: &mut Registrar) {
        register(app.mail());

        app.singleton(async |app| Ok(Bento::new(app.config().section::<BentoConfig>())));
        app.discover(env!("CARGO_CRATE_NAME"));
    }
}

/// Registers only the `bento` mail driver, for an application that sets the config section and
/// mailers itself.
pub fn register(drivers: &mut Drivers) {
    drivers.extend(DRIVER, async |app, _mailer| {
        Ok(BentoTransport::new(app.config().section::<BentoConfig>()))
    });
}
