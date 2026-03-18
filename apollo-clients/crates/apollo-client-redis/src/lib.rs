//! Redis client for Apollo platform.
//!
//! Provides a named Redis connection configured via [`RedisConfig`], instrumented
//! with OpenTelemetry DB semantic conventions, and usable with [`redis::AsyncCommands`]
//! and the [`tower`] middleware ecosystem.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod client;
mod config;
mod error;
/// Extension traits for deriving OTel operation names from raw Redis types.
pub mod ext;
mod instruments;
mod request;
mod response;
/// Test helpers for code that depends on [`RedisConnection`].
pub mod testing;

pub use client::RedisConnection;
pub use config::{ConnectionMode, RedisConfig, TlsConfig};
pub use error::RedisError;
pub use ext::{CmdExt, PipelineExt};
pub use http::Extensions;
pub use request::RedisRequest;
pub use response::{RedisResponse, ResponseError};
