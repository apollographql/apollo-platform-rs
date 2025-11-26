//! Configuration utilities for Apollo platform.
//!
//! This crate provides lightweight configuration loading utilities:
//! - YAML/JSON configuration file loading
//! - Environment variable expansion
//! - Configuration merging
//!
//! For full configuration management with schema generation and validation,
//! see `apollo-configuration-rs`.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

/// Configuration file loading
pub mod loader {
    // TODO: Implement YAML/JSON loading
}

/// Environment variable expansion
pub mod env {
    // TODO: Implement ${VAR} expansion in config values
}

/// Configuration merging
pub mod merge {
    // TODO: Implement config merging (base + overrides)
}
