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
//! A `ConfigParser` handles parsing with validation and produces helpful error messages with
//! source spans pointing to the problematic location in the config file.

mod error;

use std::{collections::HashMap, net::SocketAddr, path::Path};

use apollo_configuration::{ConfigParser, configuration, expansion::EnvVariables, types::Url};
use apollo_cors::CorsConfig;
use apollo_opentelemetry::OpenTelemetryConfig;
use apollo_qos::QosConfig;
use apollo_redaction::Redacted;
use apollo_redaction::strategy::First4Redactor;
use error::ConfigError;
use miette::{Context, IntoDiagnostic, Result};

// @readme:config-structs:start
/// Root configuration for the application.
#[configuration]
pub(crate) struct Config {
    pub listen: ListenConfig,
    pub health: HealthConfig,
    pub mcp: McpConfig,
    pub cors: CorsConfig, // @readme:cors-config
    pub qos: QosConfig,
    #[config(required)]
    pub auth: AuthConfig,
    /// Downstream MCP servers to proxy
    pub mcp_servers: HashMap<String, McpServerConfig>,
    pub telemetry: OpenTelemetryConfig,
}

/// Authentication configuration.
#[configuration]
pub(crate) struct AuthConfig {
    /// JWT signing secret (partially redacted in logs, showing first 4 characters)
    #[config(required, length(min = 1))]
    pub jwt_secret: Redacted<String, First4Redactor>, // @readme:redacted-type
}
// @readme:config-structs:end

/// Configuration for a downstream MCP server.
#[configuration]
pub(crate) struct McpServerConfig {
    /// URL of the downstream MCP server
    #[config(required)]
    pub url: Url,
    /// Claims required to access this server's tools
    pub required_claims: Vec<String>,
}

#[configuration]
pub(crate) struct ListenConfig {
    #[config(default = "127.0.0.1".to_string())]
    pub address: String,
    #[config(default = 8080)]
    pub port: u16,
}

#[configuration]
pub(crate) struct HealthConfig {
    #[config(default = "/health".to_string())]
    pub path: String,
}

#[configuration]
pub(crate) struct McpConfig {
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

        // @readme:parse-yaml
        ConfigParser::builder()
            .add_variables(EnvVariables)
            .build()
            .and_then(|parser| parser.parse_yaml(&contents))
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{IpAddr, Ipv4Addr};

    const MINIMAL_CONFIG: &str = r#"
auth:
  jwt_secret: "test-secret"
"#;

    const FULL_CONFIG: &str = r#"
listen:
  address: "0.0.0.0"
  port: 9000
health:
  path: "/healthz"
mcp:
  path: "/api/mcp"
auth:
  jwt_secret: "my-secret-key"
qos:
  timeout: 2s
  concurrency: 100
  rate_limit:
    period: 2s
    limit: 50
mcp_servers:
  calculator:
    url: "http://localhost:8080/calc"
    required_claims:
      - "calc:use"
"#;

    #[test]
    fn load_minimal_config() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.yaml");
        std::fs::write(&path, MINIMAL_CONFIG).unwrap();

        let config = Config::load(&path).unwrap();

        assert_eq!(config.auth.jwt_secret.unredact(), "test-secret");
        // Check defaults are applied
        assert_eq!(config.listen.address, "127.0.0.1");
        assert_eq!(config.listen.port, 8080);
        assert_eq!(config.health.path, "/health");
        assert_eq!(config.mcp.path, "/mcp");
    }

    #[test]
    fn load_full_config() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.yaml");
        std::fs::write(&path, FULL_CONFIG).unwrap();

        let config = Config::load(&path).unwrap();

        assert_eq!(config.listen.address, "0.0.0.0");
        assert_eq!(config.listen.port, 9000);
        assert_eq!(config.health.path, "/healthz");
        assert_eq!(config.mcp.path, "/api/mcp");
        assert_eq!(config.auth.jwt_secret.unredact(), "my-secret-key");
        assert!(config.mcp_servers.contains_key("calculator"));
    }

    #[test]
    fn load_file_not_found() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nonexistent.yaml");

        let err = Config::load(&path).unwrap_err();
        let msg = err.to_string();

        assert!(msg.contains("not found"), "expected 'not found' in: {msg}");
    }

    #[test]
    fn load_missing_required_field() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.yaml");
        std::fs::write(&path, "listen:\n  port: 8080\n").unwrap();

        let err = Config::load(&path).unwrap_err();
        let msg = format!("{err:?}");

        assert!(
            msg.contains("auth") || msg.contains("required"),
            "expected error about missing auth: {msg}"
        );
    }

    #[test]
    fn load_rejects_empty_jwt_secret() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.yaml");
        std::fs::write(&path, "auth:\n  jwt_secret: \"\"\n").unwrap();

        let err = Config::load(&path).unwrap_err();
        let msg = format!("{err:?}");

        assert!(
            msg.contains("jwt_secret") && msg.contains("minLength"),
            "expected a minLength error on jwt_secret: {msg}"
        );
    }

    #[test]
    fn load_invalid_yaml() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.yaml");
        std::fs::write(&path, "invalid: yaml: syntax:").unwrap();

        let err = Config::load(&path).unwrap_err();
        assert!(err.to_string().contains("parse"));
    }

    #[test]
    fn load_with_env_expansion() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.yaml");
        std::fs::write(
            &path,
            r#"
auth:
  jwt_secret: "${env.TEST_JWT_SECRET}"
"#,
        )
        .unwrap();

        // SAFETY: This test runs single-threaded and the var is removed immediately after use
        unsafe { std::env::set_var("TEST_JWT_SECRET", "env-secret-value") };
        let config = Config::load(&path).unwrap();
        unsafe { std::env::remove_var("TEST_JWT_SECRET") };

        assert_eq!(config.auth.jwt_secret.unredact(), "env-secret-value");
    }

    #[test]
    fn load_with_env_default() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.yaml");
        std::fs::write(
            &path,
            r#"
auth:
  jwt_secret: "${env.UNSET_VAR:-fallback-value}"
"#,
        )
        .unwrap();

        let config = Config::load(&path).unwrap();

        assert_eq!(config.auth.jwt_secret.unredact(), "fallback-value");
    }

    #[test]
    fn socket_addr_valid() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.yaml");
        std::fs::write(
            &path,
            r#"
listen:
  address: "192.168.1.1"
  port: 3000
auth:
  jwt_secret: "secret"
"#,
        )
        .unwrap();

        let config = Config::load(&path).unwrap();
        let addr = config.socket_addr().unwrap();

        assert_eq!(addr.ip(), IpAddr::V4(Ipv4Addr::new(192, 168, 1, 1)));
        assert_eq!(addr.port(), 3000);
    }

    #[test]
    fn socket_addr_invalid() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.yaml");
        std::fs::write(
            &path,
            r#"
listen:
  address: "not-an-ip"
auth:
  jwt_secret: "secret"
"#,
        )
        .unwrap();

        let config = Config::load(&path).unwrap();
        let err = config.socket_addr().unwrap_err();

        assert!(err.to_string().contains("invalid listen address"));
    }
}
