use laravel::Application;
use laravel::console::{Console, command};
use laravel::mail::{self, Message};

use crate::DRIVER;

/// Send a test email through Bento.
#[command("bento:test")]
pub async fn test(
    /// Where to send the test email. Defaults to `MAIL_FROM_ADDRESS`.
    #[arg(long)]
    to: Option<String>,
    console: &mut Console,
    app: &Application,
) -> laravel::Result<()> {
    let config = app.config();
    if config.mail.default != DRIVER {
        console.error("Bento is not your default mailer. Set `MAIL_MAILER=bento` first.");

        return Err(laravel::Error::msg("Bento is not the default mailer"));
    }
    let recipient = to.unwrap_or_else(|| config.mail.from.email().to_owned());

    console.info(format!("Sending a test email to {recipient}..."));
    mail::to(recipient.as_str())
        .send(
            Message::new()
                .subject("Bento Test Email")
                .html("<p>This is a test email from your Laravel application using the Bento transport.</p>")
                .text("This is a test email from your Laravel application using the Bento transport."),
        )
        .await?;
    console.success(format!("Test email sent. Check the inbox at {recipient}."));

    Ok(())
}
