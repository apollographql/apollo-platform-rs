//! Release configuration
//!
//! Configuration can come from `.release.toml` or environment variables.
//! Environment variables take precedence when set.

use clap::Args;
use miette::{IntoDiagnostic, Result};
use serde::Deserialize;
use std::path::Path;

/// Publishing strategy for internal dependencies
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum PublishStrategy {
    /// Use git+tag references: `{ git = "url", tag = "crate@1.0.0", version = "1.0.0" }`
    #[default]
    Git,
    /// Use crates.io references: `{ version = "1.0.0" }`
    CratesIo,
    /// Use private registry references: `{ version = "1.0.0", registry = "name" }`
    Registry,
}

impl PublishStrategy {
    /// Parse strategy from string (for env var)
    fn from_env_str(s: &str) -> Option<Self> {
        match s.to_lowercase().as_str() {
            "git" => Some(Self::Git),
            "crates-io" | "cratesio" => Some(Self::CratesIo),
            "registry" => Some(Self::Registry),
            _ => None,
        }
    }
}

/// Registry configuration from CLI args with environment variable fallbacks
#[derive(Args, Debug, Clone)]
pub struct RegistryArgs {
    /// Registry name for Cargo.toml (e.g., "apollographql-apollo-platform")
    #[arg(long, env = "CARGO_REGISTRY_NAME")]
    pub registry_name: Option<String>,
}

impl RegistryArgs {
    /// Require registry name for publishing
    pub fn require_name(&self) -> Result<&str> {
        self.registry_name.as_deref().ok_or_else(|| {
            miette::miette!("Registry strategy requires --registry-name or CARGO_REGISTRY_NAME")
        })
    }

    /// Get registry name if available
    pub fn name(&self) -> Option<&str> {
        self.registry_name.as_deref()
    }
}

/// Repository configuration (from file)
#[derive(Debug, Deserialize)]
pub struct RepositoryConfig {
    /// Git repository URL
    pub url: String,
}

/// Strategy configuration (from file)
#[derive(Debug, Deserialize)]
pub struct StrategyConfig {
    /// Publishing strategy
    pub publish: PublishStrategy,
}

/// Release configuration from `.release.toml`
#[derive(Debug, Deserialize)]
struct ReleaseConfigFile {
    repository: Option<RepositoryConfig>,
    strategy: Option<StrategyConfig>,
}

/// Resolved release configuration
///
/// Can be loaded from `.release.toml` or environment variables:
/// - `CARGO_PUBLISH_STRATEGY`: git, crates-io, or registry
/// - `GIT_REPOSITORY_URL`: Git repository URL
#[derive(Debug)]
pub struct ReleaseConfig {
    strategy: PublishStrategy,
    repo_url: String,
}

impl ReleaseConfig {
    /// Load release configuration
    ///
    /// Tries `.release.toml` first, then falls back to environment variables.
    /// Environment variables override file values when set.
    pub fn load(workspace_root: &Path) -> Result<Self> {
        let config_path = workspace_root.join(".release.toml");

        // Try to load from file
        let file_config = if config_path.exists() {
            let content = std::fs::read_to_string(&config_path).into_diagnostic()?;
            Some(toml::from_str::<ReleaseConfigFile>(&content).into_diagnostic()?)
        } else {
            None
        };

        // Resolve strategy: env var takes precedence
        let strategy = if let Ok(env_strategy) = std::env::var("CARGO_PUBLISH_STRATEGY") {
            PublishStrategy::from_env_str(&env_strategy).ok_or_else(|| {
                miette::miette!(
                    "Invalid CARGO_PUBLISH_STRATEGY '{}' (expected: git, crates-io, registry)",
                    env_strategy
                )
            })?
        } else if let Some(ref fc) = file_config {
            fc.strategy.as_ref().map(|s| s.publish).unwrap_or_default()
        } else {
            PublishStrategy::default()
        };

        // Resolve repo URL: env var takes precedence
        let repo_url = if let Ok(env_url) = std::env::var("GIT_REPOSITORY_URL") {
            env_url
        } else if let Some(ref fc) = file_config {
            fc.repository
                .as_ref()
                .map(|r| r.url.clone())
                .unwrap_or_default()
        } else {
            String::new()
        };

        // Validate: git strategy requires repo URL
        if strategy == PublishStrategy::Git && repo_url.is_empty() {
            miette::bail!(
                "Git strategy requires repository URL. Set GIT_REPOSITORY_URL or add [repository] to .release.toml"
            );
        }

        Ok(Self { strategy, repo_url })
    }

    /// Get the publishing strategy
    pub fn publish_strategy(&self) -> PublishStrategy {
        self.strategy
    }

    /// Get the repository URL
    pub fn repo_url(&self) -> &str {
        &self.repo_url
    }
}
