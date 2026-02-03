#![allow(dead_code)]

//! OpenTelemetry crate for Apollo platform.
//!
//! This crate provides a standard way to configure and use OpenTelemetry.

mod config;
mod macros;

/// Private module for macro implementation details.
/// Not part of the public API - may change without notice.
#[doc(hidden)]
pub mod __private {
    pub use opentelemetry;
}
