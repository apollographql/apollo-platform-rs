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
    /// Use git+tag references: `{ git = "url", tag = "crate@1.0.0", version = "1.0.0" }`
    Git { repo_url: String },
    /// Use crates.io references: `{ version = "1.0.0" }`
    CratesIo,
    /// Use private registry references: `{ version = "1.0.0", registry = "name" }`
    /// Full registry config available via `ReleaseConfig::registry()`
    Registry { name: String },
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
    /// Publishing strategy: "git", "crates-io", or "registry"
    pub publish: String,
}

/// Registry configuration for private registry publishing
#[derive(Debug, Deserialize, Clone)]
pub struct RegistryConfig {
    /// Registry name as used in Cargo.toml (e.g., "apollo-internal")
    pub name: String,
    /// Sparse index URL (e.g., "sparse+https://dl.cloudsmith.io/basic/apollo/internal/cargo/")
    pub index_url: String,
}

/// Release configuration loaded from `.release.toml`
#[derive(Debug, Deserialize)]
pub struct ReleaseConfig {
    /// Repository information
    pub repository: RepositoryConfig,
    /// Publishing strategy
    pub strategy: StrategyConfig,
    /// Registry configuration (required when strategy.publish = "registry")
    pub registry: Option<RegistryConfig>,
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
            "registry" => {
                if config.registry.is_none() {
                    miette::bail!(
                        "Strategy 'registry' requires a [registry] section in .release.toml"
                    );
                }
            }
            other => {
                miette::bail!(
                    "Invalid publish strategy '{}' in .release.toml (expected 'git', 'crates-io', or 'registry')",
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
            "registry" => {
                // Safe to unwrap: validated in load()
                let registry = self.registry.as_ref().unwrap();
                ReleaseStrategy::Registry {
                    name: registry.name.clone(),
                }
            }
            _ => ReleaseStrategy::Git {
                repo_url: self.repository.url.clone(),
            },
        }
    }

    /// Get the registry configuration, if using registry strategy
    pub fn registry(&self) -> Option<&RegistryConfig> {
        self.registry.as_ref()
    }
}
