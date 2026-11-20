//! Create RC branch (CI only)
//!
//! This command creates the RC branch from the release branch,
//! updates versions to the next RC (`-rc.N` by default), and rolls up changelogs.
//! It does NOT create tags - that's done by `rc-tag` after CI passes,
//! on the commit this command reports as `rc_sha`.

use super::github_output::write_github_output;
use crate::changelog_rollup::ChangelogRollup;
use crate::cmd::release::manifest::{ManifestEntry, ReleaseManifest};
use crate::cmd::release::start::{ReleaseBranchInfo, next_rc_number};
use crate::services::Context;
use crate::support::config::ReleaseConfig;
use crate::support::refusal::Refusal;
use crate::support::release_settings::{ReleaseSettings, Tags};
use crate::support::self_dependency::validate_no_self_dependencies;
use crate::version::{
    normalize_internal_dependencies, update_cargo_toml_version, update_workspace_dependency_version,
};
use crate::workspace::Workspace;
use clap::Args;
use colored::Colorize;
use miette::{Result, bail};
use semver::Version;
use std::collections::{HashMap, HashSet};

/// Create RC branch with version updates (CI only)
///
/// This is called by CI after `release rc` triggers the workflow.
/// It creates the RC branch, updates versions, and pushes - but does NOT tag.
#[derive(Args)]
pub(crate) struct RcBuildCmd {
    /// Release branch name (optional, detected from current checkout)
    pub branch: Option<String>,

    /// Dry-run mode: show what would happen without making changes
    #[arg(long)]
    pub dry_run: bool,
}

impl RcBuildCmd {
    pub(crate) fn run(&self, ctx: &Context) -> Result<()> {
        let workspace_root = ctx.workspace_root();
        // Get branch from argument or detect from current checkout
        let branch = match &self.branch {
            Some(b) => b.clone(),
            None => ctx.git.current_branch()?,
        };

        let base_info = ReleaseBranchInfo::from_any_branch(&branch)
            .ok_or_else(|| miette::miette!("Invalid release branch name: {}", branch))?;

        if self.dry_run {
            println!(
                "{}",
                "[dry-run] Preview mode - no changes will be made".yellow()
            );
            println!();
        }

        // Ensure release branch exists
        if !ctx.git.branch_exists(&base_info.branch_name)?
            && !ctx.git.remote_branch_exists(&base_info.branch_name)?
        {
            bail!("Release branch '{}' does not exist.", base_info.branch_name);
        }

        // Checkout the release branch
        ctx.git.checkout(&base_info.branch_name)?;

        // Stop before any manifest is rewritten if a crate depends on itself
        validate_no_self_dependencies(&*ctx.metadata)?;

        // Load workspace and manifest; manifest provides primary_crate and version.
        let workspace = Workspace::load_from_metadata(ctx)?;
        let manifest = ReleaseManifest::read(ctx)?.ok_or_else(|| {
            miette::miette!(
                "No .release.json found on branch '{}'",
                base_info.branch_name
            )
        })?;
        let version = Version::parse(&manifest.version)
            .map_err(|e| miette::miette!("Invalid version in manifest: {e}"))?;
        let settings = ReleaseSettings::load(workspace_root, &*ctx.fs)?;
        ensure_not_finalised(ctx, &settings.tags, &base_info, &manifest.releases)?;
        let rc_number = next_rc_number(
            &manifest.primary_crate,
            &version,
            &*ctx.git,
            &settings,
            workspace.crates.keys(),
        )?;
        let primary_rc_version = settings.prerelease.version(&version, rc_number);
        let releases: Vec<ManifestEntry> = manifest.releases;
        let crate_names: Vec<String> = releases.iter().map(|e| e.name.clone()).collect();
        let crate_list = crate_names.join(", ");

        // Create/recreate RC branch
        let rc_branch = base_info.rc_branch_name();

        println!(
            "Creating RC.{} branch for: {}",
            rc_number,
            base_info.branch_name.cyan()
        );
        println!("  Crates: {}", crate_list);
        println!();

        // Delete existing RC branch if it exists
        if ctx.git.branch_exists(&rc_branch)? {
            println!("{}", "Deleting existing RC branch...".dimmed());
            if !self.dry_run {
                ctx.git.delete_branch(&rc_branch)?;
                let _ = ctx.git.delete_remote_branch(&rc_branch, false);
            }
        }

        if self.dry_run {
            println!(
                "  {} Would create branch: {}",
                "[dry-run]".yellow(),
                rc_branch
            );
            println!(
                "  {} Would bump versions to -{}",
                "[dry-run]".yellow(),
                primary_rc_version.pre
            );
            return Ok(());
        }

        // Create new RC branch from release branch
        println!("{}", "Creating RC branch...".bold());
        ctx.git.create_branch(&rc_branch)?;

        // Build version map for all releasing crates
        let version_map: HashMap<String, Version> = releases
            .iter()
            .map(|entry| {
                let final_version =
                    Version::parse(&entry.version).expect("manifest version is valid semver");
                (
                    entry.name.clone(),
                    settings.prerelease.version(&final_version, rc_number),
                )
            })
            .collect();
        let internal_crates: HashSet<String> = version_map.keys().cloned().collect();
        let workspace_toml = workspace_root.join("Cargo.toml");

        // Update versions to -rc.N
        println!("{}", "Updating versions...".bold());
        let config = ReleaseConfig::load(workspace_root, &ctx.publish, &*ctx.fs)?;
        let rollup = ChangelogRollup::new(ctx)?;
        for entry in &releases {
            let final_version =
                Version::parse(&entry.version).expect("manifest version is valid semver");
            let name = &entry.name;
            let rc_version = settings.prerelease.version(&final_version, rc_number);
            let crate_info = workspace.get_crate(name).unwrap();
            let cargo_toml = workspace_root.join(&crate_info.path).join("Cargo.toml");

            println!("  {} -> {}", name, rc_version);
            update_cargo_toml_version(&cargo_toml, &rc_version, &*ctx.fs)?;

            // Update version in workspace dependencies (for crates using workspace = true)
            // This will create the entry if it doesn't exist
            update_workspace_dependency_version(
                &workspace_toml,
                name,
                &crate_info.path.to_string_lossy(),
                &rc_version,
                Some(config.publish()),
                &*ctx.fs,
            )?;

            // Normalize internal deps to workspace = true
            normalize_internal_dependencies(&cargo_toml, &internal_crates, &*ctx.fs)?;

            // Roll up changelog
            let crate_path = workspace_root.join(&crate_info.path);
            rollup.rollup(&crate_path, &rc_version.to_string(), false, &*ctx.fs)?;
        }

        // Update Cargo.lock to reflect version changes
        println!("{}", "Updating Cargo.lock...".dimmed());
        ctx.cargo.update_lockfile()?;

        // Commit and push RC branch
        println!("{}", "Committing and pushing...".bold());
        let rc_msg = format!("release: {} v{}", crate_list, primary_rc_version);
        ctx.git.add_all()?;
        ctx.git.commit(&rc_msg)?;
        ctx.git.force_push(false)?;

        let rc_sha = ctx.git.head_sha()?;
        write_github_output(&ctx.ci, &*ctx.fs, "rc_branch", &rc_branch)?;
        write_github_output(&ctx.ci, &*ctx.fs, "rc_sha", &rc_sha)?;

        println!();
        println!(
            "{}",
            format!("RC.{} branch created and pushed!", rc_number)
                .green()
                .bold()
        );
        println!();
        println!("Branch: {}", rc_branch.cyan());
        println!("Commit: {}", rc_sha.cyan());
        println!();
        println!("CI will now run tests. Tags will be created after CI passes.");

        Ok(())
    }
}

/// An RC previews a final release, so refuse once that release has been tagged or its
/// prep PR merged: another RC would publish a prerelease of a version that already shipped.
fn ensure_not_finalised(
    ctx: &Context,
    tags: &Tags,
    info: &ReleaseBranchInfo,
    releases: &[ManifestEntry],
) -> Result<()> {
    for entry in releases {
        let version = Version::parse(&entry.version)
            .map_err(|e| miette::miette!("Invalid version for {} in manifest: {e}", entry.name))?;
        let tag = tags.name(&entry.name, &version);
        if ctx.git.tag_exists(&tag)? {
            return Err(Refusal::new(
                "release_shipped",
                format!("Refusing to create an RC: final tag '{tag}' already exists."),
                "The release has shipped. Start a new release for further changes.",
            )
            .into());
        }
    }

    let prep_branch = info.prep_branch_name();
    if let Some(pr) = ctx.github.pr_list_by_head(&prep_branch, "all")?
        && pr.merged_at.is_some()
    {
        return Err(Refusal::new(
            "prep_merged",
            format!(
                "Refusing to create an RC: prep PR #{} ({prep_branch}) has been merged.",
                pr.number
            ),
            "Ship the release, or start a new one for further changes.",
        )
        .into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::fake::{
        FakeCargoOps, FakeFileOps, FakeGitOps, FakeGithubOps, FakeMetadataOps, FakeSemverOps,
    };
    use crate::services::{CrateMeta, PrState};

    fn test_context(git: FakeGitOps) -> Context {
        Context::test_with_all_fakes(
            git,
            FakeCargoOps::new(),
            FakeGithubOps::new(),
            FakeFileOps::new(),
            FakeMetadataOps::new(),
            FakeSemverOps::new(),
        )
    }

    #[test]
    fn test_rc_build_invalid_branch_name() {
        let git = FakeGitOps::new().with_current_branch("not-a-release-branch");
        let ctx = test_context(git);

        let cmd = RcBuildCmd {
            branch: None,
            dry_run: false,
        };

        let result = cmd.run(&ctx);
        assert!(result.is_err());
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("Invalid release branch")
        );
    }

    #[test]
    fn test_rc_build_branch_not_exists() {
        let git = FakeGitOps::new().with_current_branch("main");
        let ctx = test_context(git);

        let cmd = RcBuildCmd {
            branch: Some("release/my-crate@1.0.0".to_string()),
            dry_run: false,
        };

        let result = cmd.run(&ctx);
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("does not exist"));
    }

    #[test]
    fn test_rc_build_normalizes_rc_suffix() {
        let git = FakeGitOps::new().with_current_branch("release/my-crate@1.0.0-rc");
        let ctx = test_context(git);

        let cmd = RcBuildCmd {
            branch: None,
            dry_run: false,
        };

        // Should normalize -rc suffix and fail because branch doesn't exist
        let result = cmd.run(&ctx);
        assert!(result.is_err());
        // The error should be about branch not existing (after normalization)
        assert!(result.unwrap_err().to_string().contains("does not exist"));
    }

    #[test]
    fn test_rc_build_stops_before_any_change_when_a_crate_depends_on_itself() {
        let release_branch = "release/my-crate@1.0.0";
        let cargo_toml_path = "/test/workspace/crates/my-crate/Cargo.toml";
        let cargo_toml = "[package]\nname = \"my-crate\"\nversion = \"0.9.0\"\n";
        let git = FakeGitOps::new()
            .with_current_branch(release_branch)
            .with_branches([release_branch]);
        let git_ref = git.clone();
        let fs = FakeFileOps::with_files([
            (cargo_toml_path, cargo_toml),
            (
                "/test/workspace/.release.json",
                r#"{"primary_crate":"my-crate","version":"1.0.0","releases":[{"name":"my-crate","version":"1.0.0"}]}"#,
            ),
        ]);
        let fs_ref = fs.clone();
        let metadata = FakeMetadataOps::new().with_crate(
            CrateMeta::library("my-crate", "crates/my-crate")
                .with_version("0.9.0")
                .with_self_dependency("dev-dependencies"),
        );
        let ctx = Context::test_with_all_fakes(
            git,
            FakeCargoOps::new(),
            FakeGithubOps::new(),
            fs,
            metadata,
            FakeSemverOps::new(),
        );

        let err = RcBuildCmd {
            branch: Some(release_branch.to_string()),
            dry_run: false,
        }
        .run(&ctx)
        .unwrap_err()
        .to_string();
        assert!(err.contains("my-crate lists itself"), "got: {err}");
        assert!(git_ref.commits().is_empty());
        assert!(
            !git_ref
                .branches_snapshot()
                .contains(&format!("{release_branch}-rc"))
        );
        assert_eq!(
            fs_ref.get(std::path::Path::new(cargo_toml_path)).as_deref(),
            Some(cargo_toml)
        );
    }

    const RELEASE_BRANCH: &str = "release/my-crate@1.0.0";

    /// A release branch carrying a manifest for `my-crate@1.0.0`.
    fn release_branch_context(git: FakeGitOps, github: FakeGithubOps) -> Context {
        let git = git
            .with_current_branch(RELEASE_BRANCH)
            .with_branches([RELEASE_BRANCH]);
        let fs = FakeFileOps::with_files([
            (
                "/test/workspace/.build-tools/config.toml",
                "version = 1\n[strategy]\npublish = \"crates-io\"\n",
            ),
            ("/test/workspace/Cargo.toml", "[workspace]\n"),
            (
                "/test/workspace/crates/my-crate/Cargo.toml",
                "[package]\nname = \"my-crate\"\nversion = \"1.0.0\"\n",
            ),
            (
                "/test/workspace/.release.json",
                r#"{"primary_crate":"my-crate","version":"1.0.0","releases":[{"name":"my-crate","version":"1.0.0"}]}"#,
            ),
        ]);
        let metadata = FakeMetadataOps::new()
            .with_crate(CrateMeta::library("my-crate", "crates/my-crate").with_version("1.0.0"));
        Context::test_with_all_fakes(
            git,
            FakeCargoOps::new(),
            github,
            fs,
            metadata,
            FakeSemverOps::new(),
        )
    }

    fn run_rc_build(ctx: &Context) -> Result<()> {
        RcBuildCmd {
            branch: Some(RELEASE_BRANCH.to_string()),
            dry_run: false,
        }
        .run(ctx)
    }

    #[test]
    fn test_rc_build_refuses_when_final_tag_exists() {
        let git = FakeGitOps::new().with_tags(["my-crate@1.0.0-rc.1", "my-crate@1.0.0"]);
        let git_ref = git.clone();
        let ctx = release_branch_context(git, FakeGithubOps::new());

        let error = run_rc_build(&ctx).unwrap_err();
        let refusal = error.downcast_ref::<Refusal>().expect("a refusal");
        assert_eq!(refusal.code(), "release_shipped");
        let err = error.to_string();

        assert!(
            err.contains("final tag 'my-crate@1.0.0' already exists"),
            "got: {err}"
        );
        assert!(git_ref.commits().is_empty());
        assert!(
            !git_ref
                .branches_snapshot()
                .contains(&format!("{RELEASE_BRANCH}-rc"))
        );
    }

    #[test]
    fn test_rc_build_refuses_when_prep_pr_merged() {
        let github = FakeGithubOps::new().with_pr_state_for_head(
            format!("{RELEASE_BRANCH}-prep"),
            PrState {
                number: 42,
                state: "MERGED".to_string(),
                merged_at: Some("2026-01-15T10:00:00Z".to_string()),
            },
        );
        let git = FakeGitOps::new();
        let git_ref = git.clone();
        let ctx = release_branch_context(git, github);

        let error = run_rc_build(&ctx).unwrap_err();
        let refusal = error.downcast_ref::<Refusal>().expect("a refusal");
        assert_eq!(refusal.code(), "prep_merged");
        let err = error.to_string();

        assert!(
            err.contains("prep PR #42 (release/my-crate@1.0.0-prep) has been merged"),
            "got: {err}"
        );
        assert!(git_ref.commits().is_empty());
    }

    #[test]
    fn test_rc_build_proceeds_while_prep_pr_open() {
        let github = FakeGithubOps::new().with_pr_state_for_head(
            format!("{RELEASE_BRANCH}-prep"),
            PrState {
                number: 42,
                state: "OPEN".to_string(),
                merged_at: None,
            },
        );
        let git = FakeGitOps::new().with_tags(["my-crate@1.0.0-rc.1"]);
        let git_ref = git.clone();
        let ctx = release_branch_context(git, github);

        run_rc_build(&ctx).expect("an RC can be cut while the prep PR is open");

        assert_eq!(git_ref.commits(), ["release: my-crate v1.0.0-rc.2"]);
    }

    #[test]
    fn test_rc_build_cmd_parses_branch() {
        let cmd = RcBuildCmd {
            branch: Some("release/apollo-errors@0.2.0".to_string()),
            dry_run: false,
        };

        let info = ReleaseBranchInfo::parse(cmd.branch.as_ref().unwrap()).unwrap();
        assert_eq!(info.branch_name, "release/apollo-errors@0.2.0");
    }

    #[test]
    fn test_rc_build_cmd_normalizes_suffixes() {
        // Test -rc suffix normalization
        let branch = "release/apollo-errors@0.2.0-rc";
        let base = branch
            .strip_suffix("-rc")
            .or_else(|| branch.strip_suffix("-prep"))
            .unwrap_or(branch);
        assert_eq!(base, "release/apollo-errors@0.2.0");

        // Test -prep suffix normalization
        let branch = "release/apollo-errors@0.2.0-prep";
        let base = branch
            .strip_suffix("-rc")
            .or_else(|| branch.strip_suffix("-prep"))
            .unwrap_or(branch);
        assert_eq!(base, "release/apollo-errors@0.2.0");
    }

    #[test]
    fn test_rc_branch_name() {
        let info = ReleaseBranchInfo::parse("release/apollo-errors@0.2.0").unwrap();
        assert_eq!(info.rc_branch_name(), "release/apollo-errors@0.2.0-rc");
    }
}
