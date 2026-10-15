//! Release configuration
//!
//! Configuration can come from `.release.toml` or CLI arguments.
//! CLI arguments take precedence when set.

use crate::PublishStrategy;
use crate::policy::{Actor, Policy};
use crate::services::{FileOps, PublishConfig};
use crate::version::ResolvedPublish;
use miette::{IntoDiagnostic, Result, bail, miette};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::Path;

/// Location of the build tools' configuration, relative to the workspace root.
pub(crate) const CONFIG_FILE: &str = ".build-tools/config.toml";

/// `.build-tools/config.toml` as written. Unknown keys are refused at every level.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Config {
    version: u32,
    #[serde(default)]
    pub actors: BTreeMap<String, Actor>,
    pub policy: Option<Policy>,
}

impl Config {
    /// Parse the file's text, naming the path of any key that doesn't match the schema.
    pub(crate) fn parse(text: &str) -> Result<Self> {
        let deserializer = toml::Deserializer::parse(text).into_diagnostic()?;
        let config: Self = serde_path_to_error::deserialize(deserializer).map_err(|error| {
            let path = error.path().to_string();
            let error = error.into_inner();
            // The top level's path is ".", which tells the reader nothing.
            if path == "." {
                miette!("{error}")
            } else {
                miette!("{path}: {error}")
            }
        })?;
        if config.version != 1 {
            bail!(
                "version {} is not supported; the supported version is 1",
                config.version
            );
        }
        Ok(config)
    }
}

/// Strategy configuration (from file)
#[derive(Debug, Deserialize)]
pub(crate) struct StrategyConfig {
    /// Publishing strategy
    pub publish: PublishStrategy,
}

/// `[crates_io]` section of `.release.toml`
#[derive(Debug, Deserialize)]
struct CratesIoConfig {
    owner: Option<String>,
    license: Option<String>,
    mit_crates: Option<Vec<String>>,
}

/// `[pr_checks]` section of `.release.toml`
#[derive(Debug, Deserialize)]
struct PrChecksConfig {
    dependency_bot: Option<String>,
}

/// Release configuration from `.release.toml`
#[derive(Debug, Deserialize)]
struct ReleaseConfigFile {
    strategy: Option<StrategyConfig>,
    crates_io: Option<CratesIoConfig>,
    pr_checks: Option<PrChecksConfig>,
}

/// Resolved release configuration
///
/// Loaded from `.release.toml` with CLI overrides:
/// - `--publish-strategy`: crates-io or registry
/// - `--registry-name`: Registry name for publishing
#[derive(Debug, Clone)]
pub(crate) struct ReleaseConfig {
    publish: ResolvedPublish,
}

impl ReleaseConfig {
    /// Load release configuration
    ///
    /// Tries `.release.toml` first, CLI arguments override file values.
    pub(crate) fn load(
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

        // Build resolved publish config with validation
        let publish = match strategy {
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
    pub(crate) fn publish(&self) -> &ResolvedPublish {
        &self.publish
    }
}

fn read_release_toml(workspace_root: &Path, fs: &dyn FileOps) -> Result<Option<ReleaseConfigFile>> {
    let config_path = workspace_root.join(".release.toml");
    if !fs.exists(&config_path) {
        return Ok(None);
    }
    let content = fs.read(&config_path)?;
    Ok(Some(toml::from_str(&content).into_diagnostic()?))
}

/// Read `[crates_io] owner` from `.release.toml`.
///
/// Returns `None` if the file is absent or the field is not set.
pub(crate) fn read_crates_io_owner(
    workspace_root: &Path,
    fs: &dyn FileOps,
) -> Result<Option<String>> {
    Ok(read_release_toml(workspace_root, fs)?
        .and_then(|f| f.crates_io)
        .and_then(|c| c.owner))
}

/// Read `[crates_io] license` from `.release.toml`.
///
/// Returns `None` if the file is absent or the field is not set.
pub(crate) fn read_crates_io_license(
    workspace_root: &Path,
    fs: &dyn FileOps,
) -> Result<Option<String>> {
    Ok(read_release_toml(workspace_root, fs)?
        .and_then(|f| f.crates_io)
        .and_then(|c| c.license))
}

/// Read `[crates_io] mit_crates` from `.release.toml`.
///
/// This is the explicit allow-list of crates permitted to publish under MIT
/// instead of the workspace's default `license`. Returns an empty vec if the
/// file is absent or the field is not set.
pub(crate) fn read_crates_io_mit_crates(
    workspace_root: &Path,
    fs: &dyn FileOps,
) -> Result<Vec<String>> {
    Ok(read_release_toml(workspace_root, fs)?
        .and_then(|f| f.crates_io)
        .and_then(|c| c.mit_crates)
        .unwrap_or_default())
}

/// Read `[pr_checks] dependency_bot` from `.release.toml`.
///
/// This is the GitHub login of the account that opens automated dependency
/// update PRs. Returns `None` if the file is absent or the field is not set.
pub(crate) fn read_dependency_bot(
    workspace_root: &Path,
    fs: &dyn FileOps,
) -> Result<Option<String>> {
    Ok(read_release_toml(workspace_root, fs)?
        .and_then(|f| f.pr_checks)
        .and_then(|c| c.dependency_bot))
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
[strategy]
publish = "crates-io"
"#,
        )]);

        let cli = PublishConfig {
            strategy: Some(PublishStrategy::Registry),
            registry_name: Some("override-registry".to_string()),
        };

        let config = ReleaseConfig::load(&workspace(), &cli, &fs).unwrap();

        match config.publish() {
            ResolvedPublish::Registry { name } => {
                assert_eq!(name, "override-registry");
            }
            _ => panic!("Expected Registry strategy from CLI override"),
        }
    }

    #[test]
    fn test_read_crates_io_owner_from_file() {
        let fs = FakeFileOps::with_files([(
            "/workspace/.release.toml",
            "[crates_io]\nowner = \"github:org:team\"\n",
        )]);
        let owner = read_crates_io_owner(&workspace(), &fs).unwrap();
        assert_eq!(owner, Some("github:org:team".to_string()));
    }

    #[test]
    fn test_read_crates_io_owner_absent_when_not_set() {
        let fs = FakeFileOps::with_files([(
            "/workspace/.release.toml",
            "[strategy]\npublish = \"crates-io\"\n",
        )]);
        let owner = read_crates_io_owner(&workspace(), &fs).unwrap();
        assert_eq!(owner, None);
    }

    #[test]
    fn test_read_crates_io_owner_absent_when_no_file() {
        let owner = read_crates_io_owner(&workspace(), &FakeFileOps::new()).unwrap();
        assert_eq!(owner, None);
    }

    #[test]
    fn test_read_crates_io_license_from_file() {
        let fs = FakeFileOps::with_files([(
            "/workspace/.release.toml",
            "[crates_io]\nlicense = \"Elastic-2.0\"\n",
        )]);
        let license = read_crates_io_license(&workspace(), &fs).unwrap();
        assert_eq!(license, Some("Elastic-2.0".to_string()));
    }

    #[test]
    fn test_read_crates_io_license_absent_when_not_set() {
        let fs = FakeFileOps::with_files([(
            "/workspace/.release.toml",
            "[crates_io]\nowner = \"github:org:team\"\n",
        )]);
        let license = read_crates_io_license(&workspace(), &fs).unwrap();
        assert_eq!(license, None);
    }

    #[test]
    fn test_read_crates_io_license_absent_when_no_file() {
        let license = read_crates_io_license(&workspace(), &FakeFileOps::new()).unwrap();
        assert_eq!(license, None);
    }

    #[test]
    fn test_read_crates_io_mit_crates_from_file() {
        let fs = FakeFileOps::with_files([(
            "/workspace/.release.toml",
            "[crates_io]\nmit_crates = [\"apollo-redaction\", \"apollo-errors\"]\n",
        )]);
        let mit_crates = read_crates_io_mit_crates(&workspace(), &fs).unwrap();
        assert_eq!(
            mit_crates,
            vec!["apollo-redaction".to_string(), "apollo-errors".to_string()]
        );
    }

    #[test]
    fn test_read_crates_io_mit_crates_empty_when_not_set() {
        let fs = FakeFileOps::with_files([(
            "/workspace/.release.toml",
            "[crates_io]\nowner = \"github:org:team\"\n",
        )]);
        let mit_crates = read_crates_io_mit_crates(&workspace(), &fs).unwrap();
        assert_eq!(mit_crates, Vec::<String>::new());
    }

    #[test]
    fn test_read_crates_io_mit_crates_empty_when_no_file() {
        let mit_crates = read_crates_io_mit_crates(&workspace(), &FakeFileOps::new()).unwrap();
        assert_eq!(mit_crates, Vec::<String>::new());
    }

    #[test]
    fn test_read_dependency_bot_from_file() {
        let fs = FakeFileOps::with_files([(
            "/workspace/.release.toml",
            "[pr_checks]\ndependency_bot = \"svc-secops\"\n",
        )]);
        let bot = read_dependency_bot(&workspace(), &fs).unwrap();
        assert_eq!(bot, Some("svc-secops".to_string()));
    }

    #[test]
    fn test_read_dependency_bot_absent_when_not_set() {
        let fs = FakeFileOps::with_files([(
            "/workspace/.release.toml",
            "[strategy]\npublish = \"crates-io\"\n",
        )]);
        let bot = read_dependency_bot(&workspace(), &fs).unwrap();
        assert_eq!(bot, None);
    }

    #[test]
    fn test_no_config_file_requires_strategy() {
        let fs = FakeFileOps::new();

        let result = ReleaseConfig::load(&workspace(), &PublishConfig::default(), &fs);

        assert!(result.is_err());
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("Publish strategy not configured")
        );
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
