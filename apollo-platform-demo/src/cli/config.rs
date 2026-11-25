//! Configuration introspection commands.
//!
//! The `config schema` command exports the JSON Schema for the configuration. This is useful for:
//! - IDE autocompletion in config files (with YAML/JSON schema support)
//! - Documentation generation
//! - Validation tooling

use std::collections::HashSet;
use std::path::PathBuf;
use std::process::{Command, ExitStatus};

use apollo_errors::Error;
use clap::{Args, Subcommand};
use jsonwebtoken::{EncodingKey, Header, encode};
use miette::{Diagnostic, Result};

/// Trait for executing Claude CLI commands. Abstracted for testing.
pub(crate) trait CommandRunner {
    fn run_mcp_add(&self, config: &ClaudeConfig) -> std::io::Result<ExitStatus>;
    fn run_mcp_remove(&self, name: &str) -> std::io::Result<ExitStatus>;
}

/// Default implementation that runs the actual `claude` CLI.
#[derive(Default)]
pub(crate) struct RealCommandRunner;

impl CommandRunner for RealCommandRunner {
    fn run_mcp_add(&self, config: &ClaudeConfig) -> std::io::Result<ExitStatus> {
        Command::new("claude")
            .args([
                "mcp",
                "add",
                "--transport",
                "http",
                &config.name,
                &config.gateway_url,
                "--header",
                &config.auth_header,
            ])
            .status()
    }

    fn run_mcp_remove(&self, name: &str) -> std::io::Result<ExitStatus> {
        Command::new("claude")
            .args(["mcp", "remove", name])
            .status()
    }
}

use crate::{auth::Claims, config::Config};

const DEFAULT_CONFIG_PATH: &str = "config.yaml";

/// Errors that can occur when configuring Claude.
#[derive(Debug, Error, Diagnostic)]
pub(crate) enum ClaudeConfigError {
    #[error("invalid claim: '{claim}'")]
    #[diagnostic(
        code(config::claude::invalid_claim),
        help("valid claims are: {valid_claims}")
    )]
    InvalidClaim {
        #[extension]
        claim: String,
        #[extension]
        valid_claims: String,
    },

    #[error("failed to encode JWT")]
    #[diagnostic(code(config::claude::jwt_encode_failed))]
    JwtEncodeFailed {
        #[source]
        source: jsonwebtoken::errors::Error,
    },

    #[error("failed to run 'claude' command")]
    #[diagnostic(
        code(config::claude::command_failed),
        help("ensure Claude CLI is installed: https://docs.anthropic.com/en/docs/claude-code")
    )]
    CommandFailed {
        #[source]
        source: std::io::Error,
    },

    #[error("'claude mcp add' failed with exit code {exit_code}")]
    #[diagnostic(
        code(config::claude::mcp_add_failed),
        help("check that the MCP server name doesn't conflict with an existing configuration")
    )]
    McpAddFailed {
        #[extension]
        exit_code: String,
    },

    #[error("'claude mcp remove' failed with exit code {exit_code}")]
    #[diagnostic(code(config::claude::mcp_remove_failed))]
    McpRemoveFailed {
        #[extension]
        exit_code: String,
    },
}

#[derive(Subcommand)]
pub(crate) enum ConfigCommand {
    /// Print the JSON schema for the configuration
    Schema,
    /// Manage Claude Code MCP configuration
    #[command(subcommand)]
    Claude(ClaudeCommand),
}

#[derive(Subcommand)]
pub(crate) enum ClaudeCommand {
    /// Add MCP gateway configuration to Claude Code
    Add(ClaudeAddArgs),
    /// Remove MCP gateway configuration from Claude Code
    Remove(ClaudeRemoveArgs),
}

#[derive(Args)]
pub(crate) struct ClaudeAddArgs {
    /// Claims to include in the JWT (can be specified multiple times)
    #[arg(long = "claim")]
    claims: Vec<String>,

    /// Path to configuration file
    #[arg(short, long, default_value = DEFAULT_CONFIG_PATH)]
    config: PathBuf,

    /// User subject for the JWT
    #[arg(long, default_value = "claude-user")]
    subject: String,

    /// MCP server name for Claude config
    #[arg(long, default_value = "apollo-platform-demo")]
    name: String,
}

#[derive(Args)]
pub(crate) struct ClaudeRemoveArgs {
    /// MCP server name to remove from Claude config
    #[arg(long, default_value = "apollo-platform-demo")]
    name: String,
}

impl ConfigCommand {
    pub fn run(self) -> Result<()> {
        match self {
            Self::Schema => {
                // `export_json_schema` generates a schema from the `#[configuration]` types.
                let schema = apollo_configuration::export_json_schema::<Config>();
                println!("{}", serde_json::to_string_pretty(&schema).unwrap());
                Ok(())
            }
            Self::Claude(cmd) => cmd.run(),
        }
    }
}

impl ClaudeCommand {
    fn run(self) -> Result<()> {
        match self {
            Self::Add(args) => args.run(),
            Self::Remove(args) => args.run(),
        }
    }
}

/// Parameters for configuring Claude with the MCP gateway.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ClaudeConfig {
    pub gateway_url: String,
    pub auth_header: String,
    pub name: String,
    pub claims: Vec<String>,
}

impl ClaudeAddArgs {
    fn run(self) -> Result<()> {
        self.run_with_runner(&RealCommandRunner)
    }

    /// Run with a custom command runner (for testing).
    pub fn run_with_runner(self, runner: &impl CommandRunner) -> Result<()> {
        let config = Config::load(&self.config)?;
        let claude_config = self.build_config(&config)?;

        execute_mcp_add(runner, &claude_config)?;

        println!(
            "Successfully configured Claude with MCP gateway at {}",
            claude_config.gateway_url
        );
        println!("Claims: {:?}", claude_config.claims);

        Ok(())
    }

    /// Validates claims and builds the configuration for Claude.
    /// This is separated from `run()` to enable testing without executing commands.
    pub fn build_config(&self, config: &Config) -> Result<ClaudeConfig> {
        // Collect all valid claims from the config
        let valid_claims: HashSet<&str> = config
            .mcp_servers
            .values()
            .flat_map(|s| s.required_claims.iter().map(String::as_str))
            .collect();
        let valid_claims_str = format_claims(&valid_claims);

        // Validate that all requested claims exist
        for claim in &self.claims {
            if !valid_claims.contains(claim.as_str()) {
                return Err(ClaudeConfigError::InvalidClaim {
                    claim: claim.clone(),
                    valid_claims: valid_claims_str,
                }
                .into());
            }
        }

        // Generate JWT
        let token = generate_jwt(
            config.auth.jwt_secret.unredact(), // @readme:unredact
            &self.subject,
            &self.claims,
        )?;

        // Build gateway URL
        let gateway_url = build_gateway_url(config);

        Ok(ClaudeConfig {
            gateway_url,
            auth_header: format!("Authorization: Bearer {token}"),
            name: self.name.clone(),
            claims: self.claims.clone(),
        })
    }
}

/// Generates a JWT token with the given claims.
pub(crate) fn generate_jwt(secret: &str, subject: &str, claims: &[String]) -> Result<String> {
    let claims = Claims {
        sub: subject.to_string(),
        exp: Some(u64::MAX), // Far future expiration
        iat: Some(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs(),
        ),
        claims: claims.to_vec(),
    };

    EncodingKey::from_secret(secret.as_bytes())
        .and_then(|key| encode(&Header::default(), &claims, &key))
        .map_err(|e| ClaudeConfigError::JwtEncodeFailed { source: e }.into())
}

/// Builds the gateway URL from the configuration.
pub(crate) fn build_gateway_url(config: &Config) -> String {
    format!(
        "http://{}:{}{}",
        config.listen.address, config.listen.port, config.mcp.path
    )
}

/// Executes the `claude mcp add` command using the provided runner.
fn execute_mcp_add(runner: &impl CommandRunner, config: &ClaudeConfig) -> Result<()> {
    let status = runner
        .run_mcp_add(config)
        .map_err(|e| ClaudeConfigError::CommandFailed { source: e })?;

    if !status.success() {
        return Err(ClaudeConfigError::McpAddFailed {
            exit_code: status
                .code()
                .map(|c| c.to_string())
                .unwrap_or_else(|| "unknown".to_string()),
        }
        .into());
    }

    Ok(())
}

/// Executes the `claude mcp remove` command using the provided runner.
fn execute_mcp_remove(runner: &impl CommandRunner, name: &str) -> Result<()> {
    let status = runner
        .run_mcp_remove(name)
        .map_err(|e| ClaudeConfigError::CommandFailed { source: e })?;

    if !status.success() {
        return Err(ClaudeConfigError::McpRemoveFailed {
            exit_code: status
                .code()
                .map(|c| c.to_string())
                .unwrap_or_else(|| "unknown".to_string()),
        }
        .into());
    }

    Ok(())
}

impl ClaudeRemoveArgs {
    fn run(self) -> Result<()> {
        self.run_with_runner(&RealCommandRunner)
    }

    /// Run with a custom command runner (for testing).
    pub fn run_with_runner(self, runner: &impl CommandRunner) -> Result<()> {
        execute_mcp_remove(runner, &self.name)?;
        println!("Removed '{}' from Claude MCP configuration", self.name);
        Ok(())
    }
}

fn format_claims(claims: &HashSet<&str>) -> String {
    let mut sorted: Vec<_> = claims.iter().copied().collect();
    sorted.sort();
    sorted.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::os::unix::process::ExitStatusExt;

    /// Mock command runner that records calls and returns configurable results.
    struct MockCommandRunner {
        add_result: std::io::Result<ExitStatus>,
        remove_result: std::io::Result<ExitStatus>,
        add_calls: RefCell<Vec<ClaudeConfig>>,
        remove_calls: RefCell<Vec<String>>,
    }

    impl MockCommandRunner {
        fn success() -> Self {
            Self {
                add_result: Ok(ExitStatus::from_raw(0)),
                remove_result: Ok(ExitStatus::from_raw(0)),
                add_calls: RefCell::new(Vec::new()),
                remove_calls: RefCell::new(Vec::new()),
            }
        }

        fn with_add_failure(exit_code: i32) -> Self {
            Self {
                add_result: Ok(ExitStatus::from_raw(exit_code << 8)), // Exit codes are shifted
                remove_result: Ok(ExitStatus::from_raw(0)),
                add_calls: RefCell::new(Vec::new()),
                remove_calls: RefCell::new(Vec::new()),
            }
        }

        fn with_remove_failure(exit_code: i32) -> Self {
            Self {
                add_result: Ok(ExitStatus::from_raw(0)),
                remove_result: Ok(ExitStatus::from_raw(exit_code << 8)),
                add_calls: RefCell::new(Vec::new()),
                remove_calls: RefCell::new(Vec::new()),
            }
        }

        fn with_io_error() -> Self {
            Self {
                add_result: Err(std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    "command not found",
                )),
                remove_result: Err(std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    "command not found",
                )),
                add_calls: RefCell::new(Vec::new()),
                remove_calls: RefCell::new(Vec::new()),
            }
        }
    }

    impl CommandRunner for MockCommandRunner {
        fn run_mcp_add(&self, config: &ClaudeConfig) -> std::io::Result<ExitStatus> {
            self.add_calls.borrow_mut().push(ClaudeConfig {
                gateway_url: config.gateway_url.clone(),
                auth_header: config.auth_header.clone(),
                name: config.name.clone(),
                claims: config.claims.clone(),
            });
            match &self.add_result {
                Ok(status) => Ok(*status),
                Err(e) => Err(std::io::Error::new(e.kind(), e.to_string())),
            }
        }

        fn run_mcp_remove(&self, name: &str) -> std::io::Result<ExitStatus> {
            self.remove_calls.borrow_mut().push(name.to_string());
            match &self.remove_result {
                Ok(status) => Ok(*status),
                Err(e) => Err(std::io::Error::new(e.kind(), e.to_string())),
            }
        }
    }

    fn test_config_path() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.yaml");
        std::fs::write(
            &path,
            r#"
auth:
  jwt_secret: "test-secret"
mcp_servers:
  calculator:
    url: "http://localhost:8080/calc"
    required_claims:
      - "calc:use"
      - "calc:admin"
  weather:
    url: "http://localhost:8080/weather"
    required_claims:
      - "weather:read"
"#,
        )
        .unwrap();
        (dir, path)
    }

    #[test]
    fn format_claims_sorts_alphabetically() {
        let claims: HashSet<&str> = ["zebra", "alpha", "beta"].into_iter().collect();
        assert_eq!(format_claims(&claims), "alpha, beta, zebra");
    }

    #[test]
    fn format_claims_empty() {
        let claims: HashSet<&str> = HashSet::new();
        assert_eq!(format_claims(&claims), "");
    }

    #[test]
    fn format_claims_single() {
        let claims: HashSet<&str> = ["only"].into_iter().collect();
        assert_eq!(format_claims(&claims), "only");
    }

    #[test]
    fn schema_command_outputs_valid_json() {
        let schema = apollo_configuration::export_json_schema::<Config>();
        let json = serde_json::to_string_pretty(&schema).unwrap();

        let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert!(parsed.get("$schema").is_some());
        assert!(parsed.get("properties").is_some());
    }

    #[test]
    fn generate_jwt_creates_valid_token() {
        let token = generate_jwt("secret", "user", &["claim1".to_string()]).unwrap();
        assert!(!token.is_empty());
        assert!(token.contains('.'), "JWT should have dot separators");
    }

    #[test]
    fn build_gateway_url_formats_correctly() {
        let (_dir, path) = test_config_path();
        let config = Config::load(&path).unwrap();
        let url = build_gateway_url(&config);
        assert_eq!(url, "http://127.0.0.1:8080/mcp");
    }

    #[test]
    fn claude_add_builds_correct_config() {
        let (_dir, path) = test_config_path();
        let config = Config::load(&path).unwrap();

        let args = ClaudeAddArgs {
            claims: vec!["calc:use".to_string()],
            config: path,
            subject: "test-user".to_string(),
            name: "my-server".to_string(),
        };

        let claude_config = args.build_config(&config).unwrap();

        assert_eq!(claude_config.gateway_url, "http://127.0.0.1:8080/mcp");
        assert_eq!(claude_config.name, "my-server");
        assert_eq!(claude_config.claims, vec!["calc:use".to_string()]);
        assert!(
            claude_config
                .auth_header
                .starts_with("Authorization: Bearer ")
        );
    }

    #[test]
    fn claude_add_rejects_invalid_claim() {
        let (_dir, path) = test_config_path();
        let runner = MockCommandRunner::success();

        let args = ClaudeAddArgs {
            claims: vec!["invalid:claim".to_string()],
            config: path,
            subject: "test".to_string(),
            name: "test".to_string(),
        };

        let err = args.run_with_runner(&runner).unwrap_err();
        assert!(err.to_string().contains("invalid claim"));
        assert!(
            runner.add_calls.borrow().is_empty(),
            "should not call command"
        );
    }

    #[test]
    fn claude_add_rejects_mixed_valid_invalid_claims() {
        let (_dir, path) = test_config_path();
        let runner = MockCommandRunner::success();

        let args = ClaudeAddArgs {
            claims: vec!["calc:use".to_string(), "bad:claim".to_string()],
            config: path,
            subject: "test".to_string(),
            name: "test".to_string(),
        };

        let err = args.run_with_runner(&runner).unwrap_err();
        assert!(err.to_string().contains("bad:claim"));
    }

    #[test]
    fn claude_add_succeeds_with_valid_claims() {
        let (_dir, path) = test_config_path();
        let runner = MockCommandRunner::success();

        let args = ClaudeAddArgs {
            claims: vec!["calc:use".to_string(), "weather:read".to_string()],
            config: path,
            subject: "test-user".to_string(),
            name: "my-gateway".to_string(),
        };

        args.run_with_runner(&runner).unwrap();

        let calls = runner.add_calls.borrow();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].name, "my-gateway");
        assert_eq!(calls[0].gateway_url, "http://127.0.0.1:8080/mcp");
    }

    #[test]
    fn claude_add_handles_command_failure() {
        let (_dir, path) = test_config_path();
        let runner = MockCommandRunner::with_add_failure(1);

        let args = ClaudeAddArgs {
            claims: vec!["calc:use".to_string()],
            config: path,
            subject: "test".to_string(),
            name: "test".to_string(),
        };

        let err = args.run_with_runner(&runner).unwrap_err();
        assert!(err.to_string().contains("exit code"));
    }

    #[test]
    fn claude_add_handles_io_error() {
        let (_dir, path) = test_config_path();
        let runner = MockCommandRunner::with_io_error();

        let args = ClaudeAddArgs {
            claims: vec!["calc:use".to_string()],
            config: path,
            subject: "test".to_string(),
            name: "test".to_string(),
        };

        let err = args.run_with_runner(&runner).unwrap_err();
        assert!(err.to_string().contains("claude"));
    }

    #[test]
    fn claude_remove_succeeds() {
        let runner = MockCommandRunner::success();

        let args = ClaudeRemoveArgs {
            name: "my-server".to_string(),
        };

        args.run_with_runner(&runner).unwrap();

        let calls = runner.remove_calls.borrow();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0], "my-server");
    }

    #[test]
    fn claude_remove_handles_failure() {
        let runner = MockCommandRunner::with_remove_failure(1);

        let args = ClaudeRemoveArgs {
            name: "my-server".to_string(),
        };

        let err = args.run_with_runner(&runner).unwrap_err();
        assert!(err.to_string().contains("exit code"));
    }

    #[test]
    fn claude_remove_handles_io_error() {
        let runner = MockCommandRunner::with_io_error();

        let args = ClaudeRemoveArgs {
            name: "my-server".to_string(),
        };

        let err = args.run_with_runner(&runner).unwrap_err();
        assert!(err.to_string().contains("claude"));
    }

    #[test]
    fn error_display_messages() {
        let err = ClaudeConfigError::InvalidClaim {
            claim: "bad:claim".to_string(),
            valid_claims: "good:one, good:two".to_string(),
        };
        assert!(err.to_string().contains("bad:claim"));

        let err = ClaudeConfigError::McpAddFailed {
            exit_code: "1".to_string(),
        };
        assert!(err.to_string().contains("exit code"));

        let err = ClaudeConfigError::McpRemoveFailed {
            exit_code: "2".to_string(),
        };
        assert!(err.to_string().contains("exit code"));
    }
}
