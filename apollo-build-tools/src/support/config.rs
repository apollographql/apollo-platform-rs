//! The build tools' configuration file, `.build-tools/config.toml`
//!
//! The release commands read its `[strategy]` and `[crates_io]` sections and the release
//! settings, `check pr` reads the dependency bot from its actors, and the policy commands
//! read its actors and `[policy]`. `--publish-strategy` and `--registry-name` take
//! precedence over the file.

use crate::PublishStrategy;
use crate::policy::{Actor, BypassActor, Policy, RELEASE_APP};
use crate::services::{FileOps, PublishConfig};
use crate::support::release_settings::{
    Branches, Prerelease, ReleaseSettings, RepositorySettings, Tags,
};
use crate::version::ResolvedPublish;
use miette::{IntoDiagnostic, Result, WrapErr, bail, miette};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::Path;

/// Location of the build tools' configuration, relative to the workspace root.
pub(crate) const CONFIG_FILE: &str = ".build-tools/config.toml";

/// Files whose contents belong in [`CONFIG_FILE`], each with how to move it. They are
/// refused rather than read, so a repository can't keep settings the tools ignore.
const LEFTOVER_FILES: [(&str, &str); 3] = [
    (
        ".release.toml",
        "Move [strategy] and [crates_io] into it unchanged (a new file also needs `version = 1` at the top), and put [pr_checks] dependency_bot in [actors.dependency-bot] as login.",
    ),
    (
        "build/build-tools/release.toml",
        "Move its sections into it unchanged.",
    ),
    (
        "build/build-tools/repository.toml",
        "Keep [actors.*] at the top level, and put the rest under [policy] as [policy.settings], [policy.checks.<group>] and [[policy.ruleset]].",
    ),
];

/// The actor whose PRs `check pr` exempts from changesets when they only update dependencies.
const DEPENDENCY_BOT: &str = "dependency-bot";

/// `.build-tools/config.toml` as written. Unknown keys are refused at every level.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Config {
    version: u32,
    #[serde(default)]
    pub actors: BTreeMap<String, Actor>,
    pub policy: Option<Policy>,
    strategy: Option<StrategyConfig>,
    #[serde(default)]
    crates_io: CratesIoConfig,
    #[serde(default)]
    repository: RepositorySettings,
    #[serde(default)]
    branches: Branches,
    #[serde(default)]
    tags: Tags,
    #[serde(default)]
    prerelease: Prerelease,
    #[serde(default, rename = "ci_proof")]
    _ci_proof: bool,
}

/// `[strategy]`
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct StrategyConfig {
    publish: PublishStrategy,
}

/// `[crates_io]`
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct CratesIoConfig {
    owner: Option<String>,
    license: Option<String>,
    #[serde(default)]
    mit_crates: Vec<String>,
}

impl Config {
    /// Read and validate the file, or `None` when it doesn't exist.
    ///
    /// # Errors
    ///
    /// When `.release.toml`, `build/build-tools/release.toml` or
    /// `build/build-tools/repository.toml` still exists, or the file
    /// can't be read, doesn't match the schema, or has `[policy]` rules that are
    /// invalid taken together, such as a bypass that names an undeclared actor.
    pub(crate) fn load(workspace_root: &Path, fs: &dyn FileOps) -> Result<Option<Self>> {
        for (leftover, how) in LEFTOVER_FILES {
            if fs.exists(&workspace_root.join(leftover)) {
                bail!(
                    "{leftover} is no longer read; its settings belong in {CONFIG_FILE}. {how} Then delete {leftover}."
                );
            }
        }
        let path = workspace_root.join(CONFIG_FILE);
        if !fs.exists(&path) {
            return Ok(None);
        }
        Self::parse(&fs.read(&path)?)
            .wrap_err_with(|| format!("Invalid {CONFIG_FILE}"))
            .map(Some)
    }

    /// Parse the file's text, naming the path of any key that doesn't match the schema, and
    /// check the `[policy]` rules taken together when the file has them.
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
        let mut problems = Vec::new();
        if let Some(policy) = &config.policy {
            problems.extend(policy.problems(&config.actors, &config.branches.trunk));
        }
        problems.extend(config.release_settings().problems());
        if !problems.is_empty() {
            bail!("{}", problems.join("\n"));
        }
        Ok(config)
    }

    /// The release settings the file sets, with defaults for the rest.
    pub(crate) fn release_settings(&self) -> ReleaseSettings {
        ReleaseSettings {
            repository: self.repository.clone(),
            branches: self.branches.clone(),
            tags: self.tags.clone(),
            prerelease: self.prerelease.clone(),
        }
    }
}

/// Resolved release configuration
///
/// Loaded from `.build-tools/config.toml` with CLI overrides:
/// - `--publish-strategy`: crates-io or registry
/// - `--registry-name`: Registry name for publishing
#[derive(Debug, Clone)]
pub(crate) struct ReleaseConfig {
    publish: ResolvedPublish,
}

impl ReleaseConfig {
    /// Load release configuration, with CLI arguments overriding the file.
    pub(crate) fn load(
        workspace_root: &Path,
        cli_config: &PublishConfig,
        fs: &dyn FileOps,
    ) -> Result<Self> {
        // Loaded even when the CLI sets the strategy, so a broken file or a leftover
        // `.release.toml` is refused by every command that reads it.
        let file_strategy = Config::load(workspace_root, fs)?
            .and_then(|config| config.strategy)
            .map(|strategy| strategy.publish);
        let strategy = cli_config.strategy.or(file_strategy).ok_or_else(|| {
            miette!(
                "Publish strategy not configured. Use --publish-strategy or add [strategy] to {CONFIG_FILE}"
            )
        })?;

        let publish = match strategy {
            PublishStrategy::CratesIo => ResolvedPublish::CratesIo,
            PublishStrategy::Registry => {
                let name = cli_config.registry_name.clone().ok_or_else(|| {
                    miette!("Registry strategy requires registry name. Use --registry-name")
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

fn crates_io(workspace_root: &Path, fs: &dyn FileOps) -> Result<CratesIoConfig> {
    Ok(Config::load(workspace_root, fs)?
        .map(|config| config.crates_io)
        .unwrap_or_default())
}

/// Read `[crates_io] owner`, or `None` when the file or the key is absent.
pub(crate) fn read_crates_io_owner(
    workspace_root: &Path,
    fs: &dyn FileOps,
) -> Result<Option<String>> {
    Ok(crates_io(workspace_root, fs)?.owner)
}

/// Read `[crates_io] license`, or `None` when the file or the key is absent.
pub(crate) fn read_crates_io_license(
    workspace_root: &Path,
    fs: &dyn FileOps,
) -> Result<Option<String>> {
    Ok(crates_io(workspace_root, fs)?.license)
}

/// Read `[crates_io] mit_crates`: the crates permitted to publish under MIT instead of
/// the workspace's default `license`. Empty when the file or the key is absent.
pub(crate) fn read_crates_io_mit_crates(
    workspace_root: &Path,
    fs: &dyn FileOps,
) -> Result<Vec<String>> {
    Ok(crates_io(workspace_root, fs)?.mit_crates)
}

/// Read `[actors.dependency-bot] login`: the GitHub login of the account that opens
/// automated dependency update PRs. `None` when the file, the actor or its login is absent.
pub(crate) fn read_dependency_bot(
    workspace_root: &Path,
    fs: &dyn FileOps,
) -> Result<Option<String>> {
    Ok(Config::load(workspace_root, fs)?
        .and_then(|mut config| config.actors.remove(DEPENDENCY_BOT))
        .and_then(|actor| actor.login))
}

/// Read `[actors.release-app] bypass.app`: the slug of the GitHub App that pushes release
/// branches and merges merge-back PRs. `None` when the file, the actor or an app bypass is
/// absent.
pub(crate) fn read_release_app(workspace_root: &Path, fs: &dyn FileOps) -> Result<Option<String>> {
    Ok(Config::load(workspace_root, fs)?
        .and_then(|mut config| config.actors.remove(RELEASE_APP))
        .and_then(|actor| match actor.bypass {
            Some(BypassActor::App { slug, .. }) => Some(slug),
            _ => None,
        }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::FakeFileOps;
    use indoc::indoc;
    use std::path::PathBuf;

    fn workspace() -> PathBuf {
        PathBuf::from("/workspace")
    }

    fn with_config(text: &str) -> FakeFileOps {
        FakeFileOps::with_files([(workspace().join(CONFIG_FILE), text)])
    }

    #[test]
    fn test_load_from_file_crates_io_strategy() {
        let fs = with_config("version = 1\n[strategy]\npublish = \"crates-io\"\n");

        let config = ReleaseConfig::load(&workspace(), &PublishConfig::default(), &fs).unwrap();

        assert!(matches!(config.publish(), ResolvedPublish::CratesIo));
    }

    #[test]
    fn test_load_from_file_registry_strategy() {
        let fs = with_config("version = 1\n[strategy]\npublish = \"registry\"\n");
        let cli = PublishConfig {
            registry_name: Some("my-registry".to_string()),
            ..Default::default()
        };

        let config = ReleaseConfig::load(&workspace(), &cli, &fs).unwrap();

        match config.publish() {
            ResolvedPublish::Registry { name } => assert_eq!(name, "my-registry"),
            _ => panic!("Expected Registry strategy"),
        }
    }

    #[test]
    fn test_cli_overrides_file() {
        let fs = with_config("version = 1\n[strategy]\npublish = \"crates-io\"\n");
        let cli = PublishConfig {
            strategy: Some(PublishStrategy::Registry),
            registry_name: Some("override-registry".to_string()),
        };

        let config = ReleaseConfig::load(&workspace(), &cli, &fs).unwrap();

        match config.publish() {
            ResolvedPublish::Registry { name } => assert_eq!(name, "override-registry"),
            _ => panic!("Expected Registry strategy from CLI override"),
        }
    }

    #[test]
    fn test_no_config_file_requires_strategy() {
        let error =
            ReleaseConfig::load(&workspace(), &PublishConfig::default(), &FakeFileOps::new())
                .unwrap_err()
                .to_string();

        assert_eq!(
            error,
            "Publish strategy not configured. Use --publish-strategy or add [strategy] to .build-tools/config.toml"
        );
    }

    #[test]
    fn test_registry_strategy_requires_name() {
        let fs = with_config("version = 1\n[strategy]\npublish = \"registry\"\n");

        let error = ReleaseConfig::load(&workspace(), &PublishConfig::default(), &fs)
            .unwrap_err()
            .to_string();

        assert!(error.contains("registry name"), "{error}");
    }

    #[test]
    fn test_reads_crates_io_settings() {
        let fs = with_config(indoc! {r#"
            version = 1

            [crates_io]
            owner = "github:org:team"
            license = "Elastic-2.0"
            mit_crates = ["apollo-redaction", "apollo-errors"]
        "#});

        assert_eq!(
            read_crates_io_owner(&workspace(), &fs).unwrap().as_deref(),
            Some("github:org:team")
        );
        assert_eq!(
            read_crates_io_license(&workspace(), &fs)
                .unwrap()
                .as_deref(),
            Some("Elastic-2.0")
        );
        assert_eq!(
            read_crates_io_mit_crates(&workspace(), &fs).unwrap(),
            ["apollo-redaction", "apollo-errors"]
        );
    }

    #[test]
    fn test_crates_io_settings_default_when_absent() {
        for fs in [
            FakeFileOps::new(),
            with_config("version = 1\n[strategy]\npublish = \"crates-io\"\n"),
        ] {
            assert_eq!(read_crates_io_owner(&workspace(), &fs).unwrap(), None);
            assert_eq!(read_crates_io_license(&workspace(), &fs).unwrap(), None);
            assert!(
                read_crates_io_mit_crates(&workspace(), &fs)
                    .unwrap()
                    .is_empty()
            );
        }
    }

    #[test]
    fn test_reads_the_dependency_bot_from_its_actor() {
        let fs = with_config(indoc! {r#"
            version = 1

            [actors.dependency-bot]
            login = "svc-secops"
            bypass = { user = "svc-secops" }
        "#});

        assert_eq!(
            read_dependency_bot(&workspace(), &fs).unwrap().as_deref(),
            Some("svc-secops")
        );
    }

    #[test]
    fn test_dependency_bot_absent_without_its_actor() {
        let fs = with_config("version = 1\n[actors.release-app]\nlogin = \"r[bot]\"\n");

        assert_eq!(read_dependency_bot(&workspace(), &fs).unwrap(), None);
        assert_eq!(
            read_dependency_bot(&workspace(), &FakeFileOps::new()).unwrap(),
            None
        );
    }

    #[test]
    fn test_loads_the_committed_file() {
        let config = Config::parse(include_str!("../../../.build-tools/config.toml")).unwrap();

        assert!(matches!(
            config.strategy,
            Some(StrategyConfig {
                publish: PublishStrategy::CratesIo
            })
        ));
        assert_eq!(
            config.crates_io.owner.as_deref(),
            Some("github:apollographql:runtime-readiness")
        );
        assert!(config.policy.is_some());
        assert_eq!(
            config.actors[DEPENDENCY_BOT].login.as_deref(),
            Some("svc-secops")
        );
    }

    #[test]
    fn test_rejects_unknown_release_keys_and_names_their_path() {
        let error = Config::parse("version = 1\n[crates_io]\nmit_crate = []\n")
            .unwrap_err()
            .to_string();
        assert!(error.starts_with("crates_io.mit_crate: "), "{error}");
        assert!(error.contains("unknown field `mit_crate`"), "{error}");

        let error = Config::parse("version = 1\n[pr_checks]\ndependency_bot = \"svc-secops\"\n")
            .unwrap_err()
            .to_string();
        assert!(error.contains("unknown field `pr_checks`"), "{error}");
    }

    #[test]
    fn test_rejects_an_unsupported_version() {
        let error = Config::parse("version = 2\n").unwrap_err().to_string();
        assert_eq!(
            error,
            "version 2 is not supported; the supported version is 1"
        );
    }

    #[test]
    fn test_refuses_a_leftover_release_toml_and_names_the_new_path() {
        let fs = FakeFileOps::with_files([
            (workspace().join(".release.toml"), "[strategy]\n"),
            (workspace().join(CONFIG_FILE), "version = 1\n"),
        ]);

        let error = Config::load(&workspace(), &fs).unwrap_err().to_string();

        assert_eq!(
            error,
            ".release.toml is no longer read; its settings belong in .build-tools/config.toml. Move [strategy] and [crates_io] into it unchanged (a new file also needs `version = 1` at the top), and put [pr_checks] dependency_bot in [actors.dependency-bot] as login. Then delete .release.toml."
        );
        let error = read_dependency_bot(&workspace(), &fs)
            .unwrap_err()
            .to_string();
        assert!(
            error.starts_with(".release.toml is no longer read"),
            "{error}"
        );
    }

    #[test]
    fn test_refuses_a_leftover_release_toml_without_a_config_file() {
        let fs = FakeFileOps::with_files([(workspace().join(".release.toml"), "[strategy]\n")]);

        let error = ReleaseConfig::load(&workspace(), &PublishConfig::default(), &fs)
            .unwrap_err()
            .to_string();

        assert!(
            error.starts_with(".release.toml is no longer read"),
            "{error}"
        );
    }

    #[test]
    fn test_refuses_a_misplaced_release_toml() {
        let fs = FakeFileOps::with_files([(
            workspace().join("build/build-tools/release.toml"),
            "[strategy]\n",
        )]);

        let error = Config::load(&workspace(), &fs).unwrap_err().to_string();

        assert_eq!(
            error,
            "build/build-tools/release.toml is no longer read; its settings belong in .build-tools/config.toml. Move its sections into it unchanged. Then delete build/build-tools/release.toml."
        );
    }

    #[test]
    fn test_refuses_a_leftover_repository_toml() {
        let fs = FakeFileOps::with_files([
            (
                workspace().join("build/build-tools/repository.toml"),
                "version = 1\n",
            ),
            (workspace().join(CONFIG_FILE), "version = 1\n"),
        ]);

        let error = Config::load(&workspace(), &fs).unwrap_err().to_string();

        assert!(
            error.starts_with(
                "build/build-tools/repository.toml is no longer read; its settings belong in .build-tools/config.toml. Keep [actors.*] at the top level"
            ),
            "{error}"
        );
    }

    #[test]
    fn test_refuses_a_leftover_release_toml_when_the_cli_sets_the_strategy() {
        let fs = FakeFileOps::with_files([(workspace().join(".release.toml"), "[strategy]\n")]);
        let cli = PublishConfig {
            strategy: Some(PublishStrategy::CratesIo),
            ..Default::default()
        };

        let error = ReleaseConfig::load(&workspace(), &cli, &fs)
            .unwrap_err()
            .to_string();

        assert!(
            error.starts_with(".release.toml is no longer read"),
            "{error}"
        );
    }

    #[test]
    fn test_release_commands_refuse_policy_rules_that_break_a_whole_file_rule() {
        let fs = with_config(indoc! {r#"
            version = 1

            [strategy]
            publish = "crates-io"

            [actors.release-app]
            login = "apollo-marvin[bot]"
            bypass = { app = "apollo-marvin" }

            [policy]

            [[policy.ruleset]]
            name = "release tags"
            tags = ["*@*"]
            bypass = [{ actor = "undeclared-bot", mode = "always" }]
        "#});
        let cli = PublishConfig {
            strategy: Some(PublishStrategy::CratesIo),
            ..Default::default()
        };

        let error = ReleaseConfig::load(&workspace(), &cli, &fs).unwrap_err();

        assert_eq!(error.to_string(), "Invalid .build-tools/config.toml");
        assert_eq!(
            error.chain().nth(1).unwrap().to_string(),
            "ruleset \"release tags\": bypass names no actor \"undeclared-bot\""
        );
        assert!(read_dependency_bot(&workspace(), &fs).is_err());
    }
}
