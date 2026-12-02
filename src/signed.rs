//! Signed URLs in emails that Bento sends.
//!
//! Bento adds tracking parameters to the links in an email, which breaks a
//! [signed URL](https://github.com/laravel/rust-framework/blob/0.x/docs/urls.md#signed-urls)'s
//! signature. Validate signed routes with [`validate_signature`], which ignores those
//! parameters:
//!
//! ```
//! use laravel::routing::Router;
//!
//! async fn unsubscribe() {}
//!
//! fn routes(route: &mut Router) {
//!     route
//!         .get("/unsubscribe/{user}", unsubscribe)
//!         .middleware(bento_laravel::signed::validate_signature());
//! }
//! ```
//!
//! To ignore them on every signed URL instead, set
//! `APP_SIGNED_URL_IGNORE=utm_source,utm_medium,utm_campaign,bento_uuid`.

use laravel::http::middleware::{ValidateSignature, ValidateSignatureIgnoring};

/// The query parameters Bento adds to links in the emails it sends.
pub const TRACKING_PARAMETERS: [&str; 4] =
    ["utm_source", "utm_medium", "utm_campaign", "bento_uuid"];

/// Laravel's `ValidateSignature` middleware, ignoring Bento's [`TRACKING_PARAMETERS`].
///
/// Ignored parameters aren't covered by the signature, so never trust their values.
#[must_use]
pub fn validate_signature() -> ValidateSignatureIgnoring {
    ValidateSignature::ignore(TRACKING_PARAMETERS)
}
