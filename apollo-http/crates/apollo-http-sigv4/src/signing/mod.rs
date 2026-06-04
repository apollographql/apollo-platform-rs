//! SigV4 request signing Tower middleware.

mod chunked;
mod error;
mod layer;
mod service;

pub use error::SigV4SigningError;
pub use layer::{
    DEFAULT_BUFFERED_THRESHOLD, DEFAULT_CHUNK_SIZE, MIN_CHUNK_SIZE, SigV4SigningLayer,
};
pub use service::SigV4SigningService;

use std::time::SystemTime;

use aws_sigv4::http_request::SigningSettings;
use aws_sigv4::sign::v4;
use aws_smithy_runtime_api::client::identity::Identity;

/// Assembles [`v4::SigningParams`] from the supplied identity and request
/// fields.
///
/// Returns the v4-specific type; wrap with `.into()` when passing to
/// `aws_sigv4::http_request::sign`.
pub(super) fn build_v4_signing_params<'a>(
    identity: &'a Identity,
    region: &'a str,
    name: &'a str,
    time: SystemTime,
    settings: SigningSettings,
) -> Result<v4::SigningParams<'a, SigningSettings>, SigV4SigningError> {
    v4::SigningParams::builder()
        .identity(identity)
        .region(region)
        .name(name)
        .time(time)
        .settings(settings)
        .build()
        .map_err(|source| SigV4SigningError::SigningParams { source })
}
