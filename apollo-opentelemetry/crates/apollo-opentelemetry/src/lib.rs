#![allow(dead_code)]

//! OpenTelemetry crate for Apollo platform.
//!
//! This crate provides a standard way to configure and use OpenTelemetry.

pub(crate) mod config;
mod error;
#[cfg(feature = "otlp")]
pub(crate) mod exporters;
#[cfg(feature = "otlp")]
pub(crate) mod providers;

pub use config::OpenTelemetryConfig;
pub use error::InitError;
