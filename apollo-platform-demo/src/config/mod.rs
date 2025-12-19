//! Configuration types and loading.
//!
//! This module demonstrates the recommended pattern for application configuration using
//! `apollo-configuration`. Key features:
//!
//! - **`#[configuration]` attribute** - Generates serde derives, default handling, and validation.
//! - **`#[config(default = ...)]`** - Specifies default values inline with the field.
//! - **`#[config(range(min=..., max=...))]`** - Adds validation constraints.
//! - **Nested configuration** - Config structs can contain other config structs.
//! - **Enums with defaults** - Use `#[config(default)]` on enum variants.
//!
//! The `parse_yaml` function handles parsing with validation and produces helpful error messages
//! with source spans pointing to the problematic location in the config file.

mod error;

use std::{net::SocketAddr, path::Path};

use apollo_configuration::{ParseYamlOptions, configuration, parse_yaml};
use apollo_cors::CorsConfig;
use miette::{Context, IntoDiagnostic, Result};

use error::ConfigError;

/// Root configuration for the application.
#[configuration]
pub struct Config {
    pub listen: ListenConfig,
    pub health: HealthConfig,
    pub mcp: McpConfig,
    pub cors: CorsConfig,
    pub rate_limit: RateLimitConfig,
}

#[configuration]
#[derive(PartialEq, Eq)]
pub enum RateLimitHeaders {
    /// No rate limit headers in responses (minimal overhead)
    #[config(default)]
    Disabled,
    /// Include X-RateLimit-* headers in responses
    Enabled,
}

#[configuration]
pub struct RateLimitConfig {
    /// Maximum burst of requests allowed before rate limiting kicks in
    #[config(default = 50, range(min = 1))]
    pub burst_size: u32,
    /// Seconds between replenishing one request in the quota
    #[config(default = 1, range(min = 1))]
    pub per_second: u64,
    /// Whether to include rate limit headers in responses
    pub headers: RateLimitHeaders,
}

#[configuration]
pub struct ListenConfig {
    #[config(default = "127.0.0.1".to_string())]
    pub address: String,
    #[config(default = 8080)]
    pub port: u16,
}

#[configuration]
pub struct HealthConfig {
    #[config(default = "/health".to_string())]
    pub path: String,
}

#[configuration]
pub struct McpConfig {
    #[config(default = "/mcp".to_string())]
    pub path: String,
}

impl Config {
    pub fn load(path: &Path) -> Result<Self> {
        let absolute_path = path
            .canonicalize()
            .unwrap_or_else(|_| {
                std::env::current_dir()
                    .map(|cwd| cwd.join(path))
                    .unwrap_or_else(|_| path.to_path_buf())
            })
            .display()
            .to_string();

        let contents = std::fs::read_to_string(path).map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                ConfigError::NotFound {
                    path: absolute_path.clone(),
                }
            } else {
                ConfigError::ReadError {
                    path: absolute_path.clone(),
                    source: e,
                }
            }
        })?;

        parse_yaml(&contents, &ParseYamlOptions::default())
            .map_err(miette::Report::new)
            .wrap_err("failed to parse config file")
    }

    pub fn socket_addr(&self) -> Result<SocketAddr> {
        let ip = self
            .listen
            .address
            .parse()
            .into_diagnostic()
            .wrap_err("invalid listen address")?;

        Ok(SocketAddr::new(ip, self.listen.port))
    }
}
