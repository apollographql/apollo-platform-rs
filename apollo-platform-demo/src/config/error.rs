//! Configuration error types.
//!
//! This module demonstrates error handling with `apollo-errors`. Key patterns:
//!
//! - **`#[derive(Error, Diagnostic)]`** - Combines `thiserror` and `miette` functionality.
//! - **`#[diagnostic(code(...))]`** - Assigns a unique error code for programmatic handling.
//! - **`#[diagnostic(help(...))]`** - Provides actionable guidance to users.
//! - **`#[extension]`** - Includes the field in JSON error responses as extension data.
//! - **`#[source]`** - Chains the underlying error for full error context.

use apollo_errors::Error;
use miette::Diagnostic;

/// Errors that can occur when loading configuration.
#[derive(Debug, Error, Diagnostic)]
pub(crate) enum ConfigError {
    #[error("configuration file not found: {path}")]
    #[diagnostic(
        code(config::not_found),
        help("create a config file at this location, or use --config to specify a different path")
    )]
    NotFound {
        #[extension]
        path: String,
    },

    #[error("failed to read configuration file: {path}")]
    #[diagnostic(code(config::read_error))]
    ReadError {
        #[extension]
        path: String,
        #[source]
        source: std::io::Error,
    },
}
