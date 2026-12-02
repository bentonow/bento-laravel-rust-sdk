# Bento SDK for Laravel for Rust

[![crates.io](https://img.shields.io/crates/v/bento-laravel.svg)](https://crates.io/crates/bento-laravel)
[![docs.rs](https://img.shields.io/docsrs/bento-laravel)](https://docs.rs/bento-laravel)
[![Tests](https://github.com/bentonow/bento-laravel-rust-sdk/actions/workflows/tests.yml/badge.svg?branch=main)](https://github.com/bentonow/bento-laravel-rust-sdk/actions/workflows/tests.yml)

Send transactional email, track events, and manage subscribers from [Laravel for Rust](https://crates.io/crates/laravel-rust) with [Bento](https://bentonow.com). This is the Rust counterpart of the [Bento Laravel SDK](https://github.com/bentonow/bento-laravel-sdk) for PHP.

Need help? Join our [Discord](https://discord.gg/ssXXFRmt5F) or email support@bentonow.com.

## Features

- **Laravel mail integration**: set `MAIL_MAILER=bento` and `mail::to(..).send(..)`, Mailables, and queued mail go through Bento.
- **Event tracking**: track custom events and purchases, which trigger your Bento automations.
- **Subscriber management**: import, upsert, tag, and update subscribers.
- **API access**: broadcasts, sequences, workflows, templates, stats, and the experimental utilities.
- **Testable**: every request goes through Laravel's HTTP client, so `client::fake()` fakes Bento in your tests.

## Requirements

- Rust 1.99 or later
- `laravel-rust` 0.1.4 or later
- Bento API keys

## Getting started

### Installation

```sh
cargo add bento-laravel
```

Add the service provider in `src/app.rs`:

```rust,no_run
use std::process::ExitCode;

use bento_laravel::BentoServiceProvider;
use laravel::Application;

fn main() -> ExitCode {
    Application::configure()
        .with_providers(|providers| {
            providers.add(BentoServiceProvider);
        })
        .run()
}
```

### Configuration

Add your keys to `.env`. They are in your [Bento](https://app.bentonow.com) account settings.

```ini
BENTO_PUBLISHABLE_KEY="your-publishable-key"
BENTO_SECRET_KEY="your-secret-key"
BENTO_SITE_UUID="your-site-uuid"
MAIL_MAILER=bento
MAIL_FROM_ADDRESS="author@example.com"
```

`MAIL_FROM_ADDRESS` must be an author on your Bento site. Leave out `MAIL_MAILER` to use the API client without sending mail through Bento.

### Testing your configuration

```sh
laravel bento:test
laravel bento:test --to you@example.com
```

The command sends a test email to `MAIL_FROM_ADDRESS`, or to `--to`. It fails when Bento is not the default mailer or the send is refused.

## Sending email

```rust
use laravel::mail::{self, Message};

async fn send_welcome() -> laravel::Result<()> {
    mail::to("user@example.com")
        .send(
            Message::new()
                .subject("Welcome to Acme")
                .html("<p>Thanks for signing up.</p>"),
        )
        .await?;

    Ok(())
}
```

`queue` and `send_background` send the same way.

Bento reads the subject and body as Liquid. Pass values for your own tags, pick a layout, or send as marketing with `Options`:

```rust
use bento_laravel::Options;
use laravel::mail::Message;

fn reset_password(name: &str, link: &str) -> Message {
    Message::new()
        .subject("Reset your password, {{ name }}")
        .html("<p><a href=\"{{ link }}\">Choose a new password</a></p>")
        .with(
            Options::new()
                .personalization("name", name)
                .personalization("link", link),
        )
}
```

`Options::new().layout("123")` wraps the body in a Bento layout. `Options::new().marketing()` sends the email as marketing, so Bento skips recipients who have unsubscribed. Email is transactional by default.

## Modules

The provider registers a `Bento` client. Inject it in a handler with `Inject<Bento>`, or call `bento_laravel::client()` elsewhere. Every method returns the JSON body of Bento's answer as a `serde_json::Value`.

### Event tracking

Events trigger automations.

```rust
use bento_laravel::{Bento, Event};
use laravel::container::Inject;
use serde_json::json;

async fn finish_onboarding(bento: Inject<Bento>) -> laravel::Result<()> {
    bento
        .track(
            Event::new("$completed_onboarding", "user@example.com")
                .field("first_name", "John")
                .details(json!({ "step": "final" })),
        )
        .await?;

    Ok(())
}
```

`track_events(&[..])` sends several events in one request.

### Subscriber shortcuts

Each of these sends an event, so automations run.

```rust
use serde_json::{Map, json};

async fn shortcuts() -> laravel::Result<()> {
    let bento = bento_laravel::client().await?;
    let mut fields = Map::new();
    fields.insert("plan".into(), "pro".into());

    bento.add_subscriber("user@example.com", fields.clone()).await?;
    bento.tag_subscriber("user@example.com", "vip").await?;
    bento.remove_tag("user@example.com", "vip").await?;
    bento.update_fields("user@example.com", fields).await?;
    bento.remove_subscriber("user@example.com").await?;

    // Amounts are in cents.
    bento
        .track_purchase(
            "user@example.com",
            json!({
                "unique": { "key": "order-123" },
                "value": { "amount": 9999, "currency": "USD" },
                "cart": [{ "product_id": "sku-1", "quantity": 1, "price": 9999 }]
            }),
        )
        .await?;

    Ok(())
}
```

### Importing and upserting subscribers

Imports create new subscribers and update the rest, without triggering automations.

```rust
use bento_laravel::Subscriber;

async fn import() -> laravel::Result<serde_json::Value> {
    let bento = bento_laravel::client().await?;
    let subscriber = || {
        Subscriber::new("user@example.com")
            .first_name("John")
            .last_name("Doe")
            .tag("lead")
            .remove_tag("customers")
            .field("role", "ceo")
    };

    bento.import_subscribers(&[subscriber()]).await?;

    // Imports one subscriber, then returns the record.
    Ok(bento.upsert_subscriber(subscriber()).await?)
}
```

`upsert_subscriber` returns `Error::Rejected` when the import accepts nothing.

### Finding, creating, and commanding subscribers

```rust
use bento_laravel::{Command, CommandData};

async fn subscribers() -> laravel::Result<()> {
    let bento = bento_laravel::client().await?;

    bento.find_subscriber("user@example.com").await?;
    bento.create_subscriber("user@example.com").await?;
    bento
        .subscriber_command(&[CommandData::new(Command::RemoveTag, "user@example.com", "trial")])
        .await?;

    Ok(())
}
```

Commands are `AddTag`, `AddTagViaEvent`, `RemoveTag`, `AddField`, `RemoveField`, `Subscribe`, `Unsubscribe`, and `ChangeEmail`.

### Tags and fields

```rust
async fn tags_and_fields() -> laravel::Result<()> {
    let bento = bento_laravel::client().await?;

    bento.get_tags().await?;
    bento.create_tag("example tag").await?;
    bento.get_fields().await?;
    bento.create_field("last_name").await?;

    Ok(())
}
```

### Broadcasts

```rust
use bento_laravel::{Broadcast, BroadcastType};

async fn broadcasts() -> laravel::Result<()> {
    let bento = bento_laravel::client().await?;

    bento.get_broadcasts().await?;
    bento
        .create_broadcasts(&[
            Broadcast::new("Campaign #1 Example", "Hello world", "<p>Hi {{ visitor.first_name }}</p>")
                .kind(BroadcastType::Plain)
                .from("example@example.com", Some("John Doe"))
                .inclusive_tags("lead,mql")
                .exclusive_tags("customers")
                .segment_id("segment_123456789")
                .batch_size_per_hour(1500),
        ])
        .await?;

    Ok(())
}
```

### Sequences, workflows, templates, and forms

```rust
use bento_laravel::SequenceEmail;

async fn content() -> laravel::Result<()> {
    let bento = bento_laravel::client().await?;

    bento.get_sequences(None).await?;
    bento.get_sequences(Some(2)).await?;
    bento
        .create_sequence_email(
            "123",
            &SequenceEmail::new("Day 1: Welcome!", "<p>Thanks for signing up</p>").delay("days", 1),
        )
        .await?;
    bento.get_workflows(None).await?;
    bento.get_email_template(123).await?;
    bento.update_email_template(123, Some("Updated Subject"), Some("<p>Updated content</p>")).await?;
    bento.get_form_responses("my-form-id").await?;

    Ok(())
}
```

### Stats

```rust
async fn stats() -> laravel::Result<()> {
    let bento = bento_laravel::client().await?;

    bento.get_site_stats().await?;
    bento.get_segment_stats("123").await?;
    bento.get_report_stats("456").await?;

    Ok(())
}
```

### Utilities

```rust
use bento_laravel::ValidateEmail;

async fn utilities() -> laravel::Result<()> {
    let bento = bento_laravel::client().await?;

    bento.get_blacklist_status(None, Some("1.1.1.1")).await?;
    bento.validate_email(&ValidateEmail::new("test@example.com").name("John Snow")).await?;
    bento.get_content_moderation("Its just so fluffy!").await?;
    bento.get_gender("John Doe").await?;
    bento.geolocate_ip("1.1.1.1").await?;

    Ok(())
}
```

For an endpoint without a method, `bento.get("fetch/tags", &[])` and `bento.post("batch/events", &body)` call any path under `/api/v1`.

## Signed URLs

Bento adds `utm_source`, `utm_medium`, `utm_campaign`, and `bento_uuid` to the links in an email, which breaks a Laravel signed URL's signature. Validate signed routes with the SDK's middleware, which ignores those parameters:

```rust
use laravel::routing::Router;

async fn unsubscribe() {}

fn routes(route: &mut Router) {
    route
        .get("/unsubscribe/{user}", unsubscribe)
        .middleware(bento_laravel::signed::validate_signature());
}
```

Or ignore them on every signed URL in `.env`:

```ini
APP_SIGNED_URL_IGNORE=utm_source,utm_medium,utm_campaign,bento_uuid
```

## Errors

Client methods return `bento_laravel::Error`. A failed mail send returns a `laravel::Error` that holds one:

```rust
use bento_laravel::Error;

fn describe(error: &laravel::Error) -> Option<String> {
    let Error::Api(api) = error.downcast_ref::<Error>()? else {
        return None;
    };

    Some(format!("{} {}", api.status, api.message))
}
```

| Status | Message | What to do |
| --- | --- | --- |
| | `Bento isn't configured` | The named variable is not set. No request was made |
| `401` | `authorization failed` | Check `BENTO_PUBLISHABLE_KEY` and `BENTO_SECRET_KEY` |
| `403` | `Author not authorized to send on this account` | Use an author from your Bento site as `MAIL_FROM_ADDRESS` |
| `403` | `Your account is not approved to send emails yet` | Request sending approval in Bento |
| `400` | `Invalid Liquid syntax in ...` | Fix or escape the Liquid in the subject or body |

A queued email that Bento refuses with a 4xx status other than 408, 409, or 429 fails without another attempt. Other failures are retried by the queue.

## Things to know

1. Bento addresses each email to one subscriber. Every To and BCC recipient gets a copy of their own, and becomes a subscriber on your site if they aren't one. CC recipients are copied on the first To recipient's email. One email goes to at most 100 recipients.
2. Attachments and inline images fail the send, because Bento's transactional email API doesn't accept them. Link to the file instead.
3. Bento sends one body. The driver sends the HTML when the email has it, and the text otherwise. Custom headers and tags are not sent.
4. Bento reads `{{ }}` and `{% %}` in the subject and body as Liquid. Wrap literal braces in `{% raw %}`.
5. The from address is matched against your Bento authors, and the author's name is used. `no-reply` addresses are not supported.
6. Bento's answer has no message ID, so the sent message's `id()` is `None`.
7. The PHP SDK's `bento:install` and `bento:user-import` commands are not in this SDK yet.

## Testing your application

```rust
use laravel::http::client;
use laravel::mail::{self, Message};
use serde_json::json;

async fn sends_the_welcome_email() {
    let http = client::fake()
        .prevent_stray_requests()
        .with("https://app.bentonow.com/api/v1/batch/emails*", json!({ "results": 1, "failed": 0 }));

    mail::to("user@example.com")
        .send(Message::new().subject("Welcome").html("<p>Hi</p>"))
        .await
        .unwrap();

    http.assert_sent(|request| request.data()["emails"][0]["subject"] == "Welcome");
}
```

Put that body in a `#[laravel::test]`. Use `laravel::mail::fake()` when the test doesn't need to see the request.

## Contributing

```sh
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
```

## License

The Bento SDK for Laravel for Rust is available as open source under the terms of the [MIT License](LICENSE.md).
