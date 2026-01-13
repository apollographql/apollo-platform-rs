//! Release configuration
//!
//! Configuration can come from `.release.toml` or CLI arguments.
//! CLI arguments take precedence when set.

use crate::PublishStrategy;
use crate::services::{FileOps, PublishConfig};
use crate::version::ResolvedPublish;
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
    pub fn load(
        workspace_root: &Path,
        cli_config: &PublishConfig,
        fs: &dyn FileOps,
    ) -> Result<Self> {
        let config_path = workspace_root.join(".release.toml");

        // Try to load from file
        let file_config = if fs.exists(&config_path) {
            let content = fs.read(&config_path)?;
            Some(toml::from_str::<ReleaseConfigFile>(&content).into_diagnostic()?)
        } else {
            None
        };

        // Resolve strategy: CLI takes precedence, no default
        let strategy = if let Some(cli_strategy) = cli_config.strategy {
            Some(cli_strategy)
        } else if let Some(ref fc) = file_config {
            fc.strategy.as_ref().map(|s| s.publish)
        } else {
            None
        };

        let strategy = strategy.ok_or_else(|| {
            miette::miette!(
                "Publish strategy not configured. Use --publish-strategy or add [strategy] to .release.toml"
            )
        })?;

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::FakeFileOps;
    use std::path::PathBuf;

    fn workspace() -> PathBuf {
        PathBuf::from("/workspace")
    }

    #[test]
    fn test_load_from_file_git_strategy() {
        let fs = FakeFileOps::with_files([(
            "/workspace/.release.toml",
            r#"
[repository]
url = "https://github.com/example/repo"

[strategy]
publish = "git"
"#,
        )]);

        let config = ReleaseConfig::load(&workspace(), &PublishConfig::default(), &fs).unwrap();

        match config.publish() {
            ResolvedPublish::Git { repo_url } => {
                assert_eq!(repo_url, "https://github.com/example/repo");
            }
            _ => panic!("Expected Git strategy"),
        }
    }

    #[test]
    fn test_load_from_file_crates_io_strategy() {
        let fs = FakeFileOps::with_files([(
            "/workspace/.release.toml",
            r#"
[strategy]
publish = "crates-io"
"#,
        )]);

        let config = ReleaseConfig::load(&workspace(), &PublishConfig::default(), &fs).unwrap();

        assert!(matches!(config.publish(), ResolvedPublish::CratesIo));
    }

    #[test]
    fn test_load_from_file_registry_strategy() {
        let fs = FakeFileOps::with_files([(
            "/workspace/.release.toml",
            r#"
[strategy]
publish = "registry"
"#,
        )]);

        let cli = PublishConfig {
            registry_name: Some("my-registry".to_string()),
            ..Default::default()
        };

        let config = ReleaseConfig::load(&workspace(), &cli, &fs).unwrap();

        match config.publish() {
            ResolvedPublish::Registry { name } => {
                assert_eq!(name, "my-registry");
            }
            _ => panic!("Expected Registry strategy"),
        }
    }

    #[test]
    fn test_cli_overrides_file() {
        let fs = FakeFileOps::with_files([(
            "/workspace/.release.toml",
            r#"
[repository]
url = "https://github.com/file/repo"

[strategy]
publish = "git"
"#,
        )]);

        let cli = PublishConfig {
            strategy: Some(PublishStrategy::Git),
            repo_url: Some("https://github.com/cli/override".to_string()),
            ..Default::default()
        };

        let config = ReleaseConfig::load(&workspace(), &cli, &fs).unwrap();

        match config.publish() {
            ResolvedPublish::Git { repo_url } => {
                assert_eq!(repo_url, "https://github.com/cli/override");
            }
            _ => panic!("Expected Git strategy"),
        }
    }

    #[test]
    fn test_no_config_file_requires_strategy() {
        let fs = FakeFileOps::new();

        let cli = PublishConfig {
            repo_url: Some("https://github.com/example/repo".to_string()),
            ..Default::default()
        };

        let result = ReleaseConfig::load(&workspace(), &cli, &fs);

        assert!(result.is_err());
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("Publish strategy not configured")
        );
    }

    #[test]
    fn test_git_strategy_requires_repo_url() {
        let fs = FakeFileOps::with_files([(
            "/workspace/.release.toml",
            r#"
[strategy]
publish = "git"
"#,
        )]);

        let result = ReleaseConfig::load(&workspace(), &PublishConfig::default(), &fs);

        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("repository URL"));
    }

    #[test]
    fn test_registry_strategy_requires_name() {
        let fs = FakeFileOps::with_files([(
            "/workspace/.release.toml",
            r#"
[strategy]
publish = "registry"
"#,
        )]);

        let result = ReleaseConfig::load(&workspace(), &PublishConfig::default(), &fs);

        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("registry name"));
    }
}
