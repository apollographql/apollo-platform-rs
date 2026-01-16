//! Type support for configuration values.
//!
//! This module provides [`Validate`](crate::Validate) implementations and serde helpers
//! for types commonly used in configuration. External types are re-exported so users
//! only need to depend on `apollo-configuration`.
//!
//! The `#[configuration]` macro automatically injects the necessary `#[serde(with = "...")]`
//! attributes when it detects supported types.

mod arc;
mod boxed;
mod option;
mod vec;

#[cfg(feature = "duration")]
pub mod duration;

#[cfg(feature = "http")]
pub mod http;

pub mod ip;

#[cfg(feature = "regex")]
pub mod regex;

#[cfg(feature = "url")]
pub mod url;

#[cfg(feature = "redaction")]
pub mod redaction;
