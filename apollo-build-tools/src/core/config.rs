//! Release configuration
//!
//! Configuration can come from `.release.toml` or CLI arguments.
//! CLI arguments take precedence when set.

use super::services::PublishConfig;
use crate::version::ResolvedPublish;
use crate::PublishStrategy;
use miette::{IntoDiagnostic, Result};
use serde::Deserialize;
use std::path::Path;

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
/// Loaded from `.release.toml` with CLI overrides:
/// - `--publish-strategy`: git, crates-io, or registry
/// - `--repo-url`: Git repository URL
/// - `--registry-name`: Registry name for publishing
#[derive(Debug)]
pub struct ReleaseConfig {
    publish: ResolvedPublish,
}

impl ReleaseConfig {
    /// Load release configuration
    ///
    /// Tries `.release.toml` first, CLI arguments override file values.
    pub fn load(workspace_root: &Path, cli_config: &PublishConfig) -> Result<Self> {
        let config_path = workspace_root.join(".release.toml");

        // Try to load from file
        let file_config = if config_path.exists() {
            let content = std::fs::read_to_string(&config_path).into_diagnostic()?;
            Some(toml::from_str::<ReleaseConfigFile>(&content).into_diagnostic()?)
        } else {
            None
        };

        // Resolve strategy: CLI takes precedence
        let strategy = if let Some(cli_strategy) = cli_config.strategy {
            cli_strategy
        } else if let Some(ref fc) = file_config {
            fc.strategy
                .as_ref()
                .map(|s| s.publish)
                .unwrap_or_default()
        } else {
            PublishStrategy::default()
        };

        // Resolve repo URL: CLI takes precedence
        let repo_url = if let Some(ref cli_url) = cli_config.repo_url {
            cli_url.clone()
        } else if let Some(ref fc) = file_config {
            fc.repository
                .as_ref()
                .map(|r| r.url.clone())
                .unwrap_or_default()
        } else {
            String::new()
        };

        // Build resolved publish config with validation
        let publish = match strategy {
            PublishStrategy::Git => {
                if repo_url.is_empty() {
                    miette::bail!(
                        "Git strategy requires repository URL. Use --repo-url or add [repository] to .release.toml"
                    );
                }
                ResolvedPublish::Git { repo_url }
            }
            PublishStrategy::CratesIo => ResolvedPublish::CratesIo,
            PublishStrategy::Registry => {
                let name = cli_config.registry_name.clone().ok_or_else(|| {
                    miette::miette!("Registry strategy requires registry name. Use --registry-name")
                })?;
                ResolvedPublish::Registry { name }
            }
        };

        Ok(Self { publish })
    }

    /// Get the resolved publish configuration
    pub fn publish(&self) -> &ResolvedPublish {
        &self.publish
    }
}
