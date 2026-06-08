//! Publish crates to cargo registry
//!
//! This command publishes crates to a cargo registry after tags have been pushed.

use crate::cmd::release::start::ReleaseBranchInfo;
use crate::release_plan::{CrateRelease, ReleasePlan, create_release_plan_from_git};
use crate::services::{CargoOps, Context};
use crate::support::config::ReleaseConfig;
use crate::version::ResolvedPublish;
use crate::workspace::Workspace;
use clap::Args;
use colored::Colorize;
use miette::Result;

/// Publish crates to cargo registry
///
/// This command publishes crates to a cargo registry. It should be run after
/// `release tag --push` has successfully pushed the git tags.
///
/// Only applicable for `registry` or `crates-io` publish strategies.
#[derive(Args)]
pub(crate) struct CargoPublishCmd {
    /// Release branch name (optional, detected from current checkout)
    pub branch: Option<String>,

    /// Dry-run mode: show what would happen without making changes
    #[arg(long)]
    pub dry_run: bool,
}

impl CargoPublishCmd {
    pub(crate) fn run(&self, ctx: &Context) -> Result<()> {
        let workspace_root = ctx.workspace_root();

        // Load release configuration
        let config = ReleaseConfig::load(workspace_root, &ctx.publish, &*ctx.fs)?;
        let publish = config.publish().clone();

        // Get branch from argument or detect from current checkout
        let branch = match &self.branch {
            Some(b) => b.clone(),
            None => ctx.git.current_branch()?,
        };

        // Parse release branch info
        let base_branch = branch
            .strip_suffix("-final")
            .or_else(|| branch.strip_suffix("-rc"))
            .unwrap_or(&branch);

        let info = ReleaseBranchInfo::parse(base_branch)
            .ok_or_else(|| miette::miette!("Invalid release branch name: {}", branch))?;

        // Load workspace and create release plan by comparing versions against main
        let workspace = Workspace::load_from_metadata(ctx)?;
        let plan = create_release_plan_from_git(
            &workspace,
            &info.primary_crate,
            &*ctx.git,
            "origin/main",
        )?;

        print_plan(&plan, &workspace);

        if self.dry_run {
            println!(
                "{}",
                "[dry-run] Would publish the following crates:".yellow()
            );
            for release in &plan.releases {
                println!("  {} v{}", release.name.cyan(), release.new_version);
            }
        } else {
            match &publish {
                ResolvedPublish::CratesIo => {
                    println!("{}", "Publishing crates to crates.io:".bold());
                    publish_to_crates_io(&plan.releases, &*ctx.cargo)?;
                }
                ResolvedPublish::Registry { name } => {
                    println!("{}", "Publishing crates to registry:".bold());
                    publish_to_registry(&plan.releases, &*ctx.cargo, name)?;
                }
            }
        }

        println!();
        if self.dry_run {
            println!("{}", "[dry-run] No crates were published.".yellow());
        } else {
            println!("{}", "Crates published successfully!".green().bold());
        }

        Ok(())
    }
}

fn print_plan(plan: &ReleasePlan, workspace: &Workspace) {
    let release_set: std::collections::HashSet<_> =
        plan.releases.iter().map(|r| r.name.as_str()).collect();

    println!("{}", "Release Plan:".bold());
    println!("  Primary crate: {}", plan.primary_crate.cyan());
    println!("  Crates to publish: {}", plan.releases.len());
    println!();

    println!("{}", "Publish order (dependencies first):".bold());
    for (i, release) in plan.releases.iter().enumerate() {
        let crate_info = workspace.get_crate(&release.name);
        let deps_in_release: Vec<_> = crate_info
            .map(|info| {
                info.internal_deps
                    .keys()
                    .filter(|dep| release_set.contains(dep.as_str()))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();

        if deps_in_release.is_empty() {
            println!(
                "  {}. {} v{} (no deps in release)",
                i + 1,
                release.name.cyan(),
                release.new_version
            );
        } else {
            println!(
                "  {}. {} v{} (depends on: {})",
                i + 1,
                release.name.cyan(),
                release.new_version,
                deps_in_release.join(", ").dimmed()
            );
        }
    }
    println!();
}

fn publish_to_crates_io(releases: &[CrateRelease], cargo: &dyn CargoOps) -> Result<()> {
    for release in releases {
        println!(
            "  Publishing {} v{}...",
            release.name.cyan(),
            release.new_version
        );
        cargo.publish_crates_io(&release.name, false)?;
        println!("    {}", "Done".green());
    }
    Ok(())
}

fn publish_to_registry(
    releases: &[CrateRelease],
    cargo: &dyn CargoOps,
    registry: &str,
) -> Result<()> {
    for release in releases {
        println!(
            "  Publishing {} v{}...",
            release.name.cyan(),
            release.new_version
        );
        cargo.publish(&release.name, registry, false)?;
        println!("    {}", "Done".green());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PublishStrategy;
    use crate::services::fake::{
        FakeCargoOps, FakeFileOps, FakeGitOps, FakeGithubOps, FakeMetadataOps, FakeSemverOps,
    };
    use crate::services::{CrateMeta, PublishConfig};

    fn release_toml_crates_io() -> &'static str {
        "[strategy]\npublish = \"crates-io\"\n"
    }

    fn release_toml_registry() -> &'static str {
        "[strategy]\npublish = \"registry\"\n"
    }

    /// Build a Context wired up for cargo-publish tests.
    ///
    /// The fake git reports `release/my-crate@0.2.0` as the current branch,
    /// and pretends `crates/my-crate/Cargo.toml` changed relative to `origin/main`
    /// (old version 0.1.0, new version 0.2.0 from FakeMetadataOps).
    fn test_context(
        cargo: FakeCargoOps,
        release_toml: &str,
        publish_config: PublishConfig,
    ) -> Context {
        let git = FakeGitOps::new()
            .with_current_branch("release/my-crate@0.2.0")
            .with_changed_files(["crates/my-crate/Cargo.toml"])
            .with_file_content(
                "origin/main",
                "crates/my-crate/Cargo.toml",
                "[package]\nname = \"my-crate\"\nversion = \"0.1.0\"\n",
            );

        let fs = FakeFileOps::with_files([("/test/workspace/.release.toml", release_toml)]);

        let metadata = FakeMetadataOps::new()
            .with_crate(CrateMeta::library("my-crate", "crates/my-crate").with_version("0.2.0"));

        let mut ctx = Context::test_with_all_fakes(
            git,
            cargo,
            FakeGithubOps::new(),
            fs,
            metadata,
            FakeSemverOps::new(),
        );
        ctx.publish = publish_config;
        ctx
    }

    // -------------------------------------------------------------------------
    // publish_to_crates_io

    #[test]
    fn test_publish_to_crates_io_publishes_all_releases() {
        let releases = vec![
            CrateRelease {
                name: "crate-a".to_string(),
                current_version: semver::Version::new(0, 1, 0),
                new_version: semver::Version::new(0, 2, 0),
                bump_type: crate::commits::BumpLevel::Minor,
                reason: crate::release_plan::ReleaseReason::FirstRelease { commits: vec![] },
            },
            CrateRelease {
                name: "crate-b".to_string(),
                current_version: semver::Version::new(0, 1, 0),
                new_version: semver::Version::new(0, 2, 0),
                bump_type: crate::commits::BumpLevel::Minor,
                reason: crate::release_plan::ReleaseReason::FirstRelease { commits: vec![] },
            },
        ];

        let cargo = FakeCargoOps::new();
        publish_to_crates_io(&releases, &cargo).unwrap();

        assert_eq!(
            cargo.published_crates_io(),
            vec!["crate-a", "crate-b"],
            "all crates should be published to crates.io in order"
        );
        assert!(
            cargo.published_registry().is_empty(),
            "no crates should be published to a private registry"
        );
    }

    #[test]
    fn test_publish_to_registry_publishes_all_releases() {
        let releases = vec![
            CrateRelease {
                name: "crate-a".to_string(),
                current_version: semver::Version::new(0, 1, 0),
                new_version: semver::Version::new(0, 2, 0),
                bump_type: crate::commits::BumpLevel::Minor,
                reason: crate::release_plan::ReleaseReason::FirstRelease { commits: vec![] },
            },
            CrateRelease {
                name: "crate-b".to_string(),
                current_version: semver::Version::new(0, 1, 0),
                new_version: semver::Version::new(0, 2, 0),
                bump_type: crate::commits::BumpLevel::Minor,
                reason: crate::release_plan::ReleaseReason::FirstRelease { commits: vec![] },
            },
        ];

        let cargo = FakeCargoOps::new();
        publish_to_registry(&releases, &cargo, "my-private-registry").unwrap();

        assert_eq!(
            cargo.published_registry(),
            vec![
                ("crate-a".to_string(), "my-private-registry".to_string()),
                ("crate-b".to_string(), "my-private-registry".to_string()),
            ],
            "all crates should be published to the named registry in order"
        );
        assert!(
            cargo.published_crates_io().is_empty(),
            "no crates should be published to crates.io"
        );
    }

    // -------------------------------------------------------------------------
    // CargoPublishCmd::run — error paths and dry-run via the full context

    #[test]
    fn test_run_crates_io_dry_run_succeeds() {
        let ctx = test_context(
            FakeCargoOps::new(),
            release_toml_crates_io(),
            PublishConfig {
                strategy: Some(PublishStrategy::CratesIo),
                ..Default::default()
            },
        );

        let cmd = CargoPublishCmd {
            branch: Some("release/my-crate@0.2.0".to_string()),
            dry_run: true,
        };

        assert!(
            cmd.run(&ctx).is_ok(),
            "dry-run with crates-io should succeed"
        );
    }

    #[test]
    fn test_run_registry_dry_run_succeeds() {
        let ctx = test_context(
            FakeCargoOps::new(),
            release_toml_registry(),
            PublishConfig {
                strategy: Some(PublishStrategy::Registry),
                registry_name: Some("my-registry".to_string()),
            },
        );

        let cmd = CargoPublishCmd {
            branch: Some("release/my-crate@0.2.0".to_string()),
            dry_run: true,
        };

        assert!(
            cmd.run(&ctx).is_ok(),
            "dry-run with registry strategy should succeed"
        );
    }

    #[test]
    fn test_run_invalid_branch_name_fails() {
        let ctx = test_context(
            FakeCargoOps::new(),
            release_toml_crates_io(),
            PublishConfig {
                strategy: Some(PublishStrategy::CratesIo),
                ..Default::default()
            },
        );

        let cmd = CargoPublishCmd {
            branch: Some("not-a-release-branch".to_string()),
            dry_run: false,
        };

        let result = cmd.run(&ctx);
        assert!(result.is_err());
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("Invalid release branch"),
            "error should mention invalid branch name"
        );
    }

    #[test]
    fn test_run_no_version_bump_fails() {
        // Set up git with no changed files — no version bump detected
        let git = FakeGitOps::new()
            .with_current_branch("release/my-crate@0.2.0")
            .with_changed_files([] as [&str; 0]); // no Cargo.toml changes

        let fs =
            FakeFileOps::with_files([("/test/workspace/.release.toml", release_toml_crates_io())]);

        let metadata = FakeMetadataOps::new()
            .with_crate(CrateMeta::library("my-crate", "crates/my-crate").with_version("0.2.0"));

        let mut ctx = Context::test_with_all_fakes(
            git,
            FakeCargoOps::new(),
            FakeGithubOps::new(),
            fs,
            metadata,
            FakeSemverOps::new(),
        );
        ctx.publish = PublishConfig {
            strategy: Some(PublishStrategy::CratesIo),
            ..Default::default()
        };

        let cmd = CargoPublishCmd {
            branch: Some("release/my-crate@0.2.0".to_string()),
            dry_run: false,
        };

        let result = cmd.run(&ctx);
        assert!(result.is_err());
        assert!(
            result.unwrap_err().to_string().contains("No version bumps"),
            "error should mention no version bumps"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{PublishStrategy};
    use crate::services::{CrateMeta, PublishConfig};
    use crate::services::fake::{
        FakeCargoOps, FakeFileOps, FakeGitOps, FakeGithubOps, FakeMetadataOps, FakeSemverOps,
    };

    fn registry_context(git: FakeGitOps, metadata: FakeMetadataOps) -> Context {
        let fs = FakeFileOps::with_files([(
            "/test/workspace/.release.toml",
            "[strategy]\npublish = \"registry\"\n",
        )]);
        let publish = PublishConfig {
            strategy: Some(PublishStrategy::Registry),
            registry_name: Some("test-registry".to_string()),
        };
        Context::test_with_all_fakes(
            git,
            FakeCargoOps::new(),
            FakeGithubOps::new(),
            fs,
            metadata,
            FakeSemverOps::new(),
        )
        .with_publish_config(publish)
    }

    fn git_with_bumped_crate(branch: &str) -> FakeGitOps {
        let old_toml = "[package]\nname = \"my-crate\"\nversion = \"0.9.0\"\n";
        FakeGitOps::new()
            .with_current_branch(branch)
            .with_branches([branch])
            .with_changed_files(["crates/my-crate/Cargo.toml"])
            .with_file_content("origin/main", "crates/my-crate/Cargo.toml", old_toml)
    }

    fn metadata_at(version: &str) -> FakeMetadataOps {
        FakeMetadataOps::new().with_crate(
            CrateMeta::library("my-crate", "crates/my-crate").with_version(version),
        )
    }

    #[test]
    fn test_cargo_publish_dry_run() {
        let git = git_with_bumped_crate("release/my-crate@1.0.0");
        let ctx = registry_context(git, metadata_at("1.0.0"));

        let cmd = CargoPublishCmd {
            branch: Some("release/my-crate@1.0.0".to_string()),
            dry_run: true,
        };

        assert!(cmd.run(&ctx).is_ok());
    }

    #[test]
    fn test_cargo_publish_invalid_branch() {
        let git = FakeGitOps::new().with_current_branch("not-a-release-branch");
        let ctx = registry_context(git, FakeMetadataOps::new());

        let cmd = CargoPublishCmd {
            branch: Some("not-a-release-branch".to_string()),
            dry_run: false,
        };

        let result = cmd.run(&ctx);
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("Invalid release branch"));
    }

    #[test]
    fn test_cargo_publish_publishes_crates_to_registry() {
        let git = git_with_bumped_crate("release/my-crate@1.0.0");
        let ctx = registry_context(git, metadata_at("1.0.0"));

        let cmd = CargoPublishCmd {
            branch: Some("release/my-crate@1.0.0".to_string()),
            dry_run: false,
        };

        let result = cmd.run(&ctx);
        assert!(result.is_ok(), "expected Ok, got: {:?}", result);
    }
}
