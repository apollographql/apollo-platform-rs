#![allow(dead_code)]

//! OpenTelemetry crate for Apollo platform.
//!
//! This crate provides a standard way to configure and use OpenTelemetry.

mod config;
mod into_value;
mod macros;

pub use into_value::IntoValue;

/// Re-export the `#[traced]` attribute macro.
pub use apollo_opentelemetry_macros::traced;

/// Private module for macro implementation details.
/// Not part of the public API - may change without notice.
#[doc(hidden)]
pub mod __private {
    pub use crate::IntoValue;
    pub use opentelemetry;
}
