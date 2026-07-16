//! AWS SigV4 request signing middleware for Apollo platform HTTP clients.
//!
//! # Quick start
//!
//! Build a [`SigV4SigningLayer`] from a [`SigV4Config`] and compose it with
//! your HTTP client using [`tower::ServiceBuilder`]. See [`SigV4SigningLayer`]
//! for a usage example and layer-placement requirements.
//!
//! # Body size requirement
//!
//! Both signing modes require the body size upfront. If
//! `body.size_hint().exact()` returns `None`, the layer rejects the request
//! with [`SigV4SigningError::UnknownBodySize`]. For genuinely streaming
//! sources, use S3 multipart upload: split the stream into fixed-size parts,
//! upload each part with a known `Content-Length`, then complete the upload.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod byte_size;
mod config;
#[allow(dead_code, unused_imports)]
mod credentials;
mod signing;

pub use config::{
    AssumeRoleCredentials, BodySigning, ChunkedSigningConfig, Credentials, DefaultChainCredentials,
    HardcodedCredentials, SigV4Config,
};
pub use signing::{SigV4SigningError, SigV4SigningLayer, SigV4SigningService};
