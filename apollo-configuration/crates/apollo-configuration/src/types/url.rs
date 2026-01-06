//! Support for URL types in configuration.
//!
//! URLs use native serde support, so no custom serde helpers are needed.

use crate::Validate;

/// Re-export `url::Url` so users don't need to add the dependency.
pub use url::Url;

impl Validate for Url {}
