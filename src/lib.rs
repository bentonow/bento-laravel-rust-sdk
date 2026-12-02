//! The [Bento](https://bentonow.com) SDK for [Laravel for Rust](https://docs.rs/laravel-rust):
//! send transactional email through Bento, track events, and manage subscribers.
//!
//! Add the [service provider](BentoServiceProvider):
//!
//! ```no_run
//! use std::process::ExitCode;
//!
//! use bento_laravel::BentoServiceProvider;
//! use laravel::Application;
//!
//! fn main() -> ExitCode {
//!     Application::configure()
//!         .with_providers(|providers| {
//!             providers.add(BentoServiceProvider);
//!         })
//!         .run()
//! }
//! ```
//!
//! Set `MAIL_MAILER=bento` and your Bento keys, then send email and track events:
//!
//! ```no_run
//! use laravel::mail::{self, Message};
//!
//! # async fn example() -> laravel::Result<()> {
//! mail::to("user@example.com")
//!     .send(Message::new().subject("Welcome").html("<p>Thanks for signing up.</p>"))
//!     .await?;
//!
//! let bento = bento_laravel::client().await?;
//! bento.tag_subscriber("user@example.com", "customer").await?;
//! # Ok(()) }
//! ```
//!
//! Requests go through Laravel's HTTP client, so `laravel::http::client::fake()` fakes them in
//! tests. The [README](https://github.com/bentonow/bento-laravel-rust-sdk#readme) is the guide.

mod client;
mod config;
mod console;
mod error;
mod options;
mod provider;
pub mod signed;
mod transport;
mod types;

pub use client::Bento;
pub use config::{BentoConfig, DEFAULT_BASE_URL, DRIVER};
pub use error::{ApiError, Error};
pub use options::Options;
pub use provider::{BentoServiceProvider, register};
pub use transport::BentoTransport;
pub use types::{
    Broadcast, BroadcastType, Command, CommandData, Event, SequenceEmail, Subscriber, ValidateEmail,
};

/// The application's Bento client, which the service provider registers.
///
/// In a handler, inject it with `Inject<Bento>` instead.
///
/// # Errors
///
/// Fails when the service provider isn't registered.
pub async fn client() -> laravel::Result<laravel::container::Inject<Bento>> {
    laravel::container::resolve::<Bento>().await
}

/// Compiles the README examples as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
pub struct ReadmeDoctests;
