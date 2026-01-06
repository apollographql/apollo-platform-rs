//! Support for [`std::time::Duration`] in configuration.
//!
//! Durations are parsed using human-readable format: `30s`, `5m`, `1h30m`, `100ms`.
//!
//! The `#[configuration]` macro automatically injects `#[serde(with = "...")]`
//! for Duration fields.

use crate::Validate;

/// Serde helper for human-readable duration format.
///
/// Automatically applied by `#[configuration]` macro for `std::time::Duration` fields.
pub mod serde {
    pub use humantime_serde::*;
}

impl Validate for std::time::Duration {}
