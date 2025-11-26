//! Release configuration loading
//!
//! This module handles loading the `.release.toml` configuration file from the
//! workspace root, which controls how dependencies are transformed during release.

use miette::{IntoDiagnostic, Result};
use serde::Deserialize;
use std::path::Path;

/// Release strategy for internal dependencies
#[derive(Debug, Clone)]
pub enum ReleaseStrategy {
    /// Use git+tag references: `{ git = "url", tag = "crate-v1.0.0", version = "1.0.0" }`
    Git { repo_url: String },
    /// Use crates.io references: `{ version = "1.0.0" }`
    CratesIo,
}

/// Repository configuration
#[derive(Debug, Deserialize)]
pub struct RepositoryConfig {
    /// Git repository URL (e.g., "<https://github.com/apollographql/apollo-platform-rs>")
    pub url: String,
}

/// Strategy configuration
#[derive(Debug, Deserialize)]
pub struct StrategyConfig {
    /// Publishing strategy: "git" or "crates-io"
    pub publish: String,
}

/// Release configuration loaded from `.release.toml`
#[derive(Debug, Deserialize)]
pub struct ReleaseConfig {
    /// Repository information
    pub repository: RepositoryConfig,
    /// Publishing strategy
    pub strategy: StrategyConfig,
}

impl ReleaseConfig {
    /// Load release configuration from the workspace root
    ///
    /// Looks for `.release.toml` in the workspace root directory.
    pub fn load(workspace_root: &Path) -> Result<Self> {
        let config_path = workspace_root.join(".release.toml");

        if !config_path.exists() {
            miette::bail!(
                "Missing release configuration: .release.toml not found in {}",
                workspace_root.display()
            );
        }

        let content = std::fs::read_to_string(&config_path).into_diagnostic()?;
        let config: ReleaseConfig = toml::from_str(&content).into_diagnostic()?;

        // Validate strategy
        match config.strategy.publish.as_str() {
            "git" | "crates-io" => {}
            other => {
                miette::bail!(
                    "Invalid publish strategy '{}' in .release.toml (expected 'git' or 'crates-io')",
                    other
                );
            }
        }

        Ok(config)
    }

    /// Get the release strategy based on configuration
    pub fn release_strategy(&self) -> ReleaseStrategy {
        match self.strategy.publish.as_str() {
            "crates-io" => ReleaseStrategy::CratesIo,
            _ => ReleaseStrategy::Git {
                repo_url: self.repository.url.clone(),
            },
        }
    }
}
