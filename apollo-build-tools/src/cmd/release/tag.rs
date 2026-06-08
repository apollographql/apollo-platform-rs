//! Create git tags for a release
//!
//! This command is used by CI to tag releases after the final PR is merged.

use crate::cmd::release::start::ReleaseBranchInfo;
use crate::release_plan::{CrateRelease, create_release_plan_from_git};
use crate::services::Context;
use crate::support::git;
use crate::version::tag_name;
use crate::workspace::Workspace;
use clap::Args;
use colored::Colorize;
use miette::{Result, bail};
use regex::Regex;

/// Create git tags for a release
///
/// This command is used by CI. After the final PR is merged,
/// CI calls this command to create git tags for all crates in the release.
///
/// By default, tags are created locally only (safe for CI pre-build).
/// Use `--push` to also push tags to the remote after CI passes.
#[derive(Args)]
pub(crate) struct TagCmd {
    /// Release branch name (optional, detected from current checkout)
    pub branch: Option<String>,

    /// Push tags to remote after creating them (default: local only)
    #[arg(long)]
    pub push: bool,

    /// Dry-run mode: show what would happen without making changes
    #[arg(long)]
    pub dry_run: bool,
}

impl TagCmd {
    pub(crate) fn run(&self, ctx: &Context) -> Result<()> {
        // Get branch from argument or detect from current checkout
        let branch = match &self.branch {
            Some(b) => b.clone(),
            None => ctx.git.current_branch()?,
        };

        // Determine if this is an RC or final tag based on branch name
        if branch.ends_with("-rc") {
            self.tag_rc(ctx, &branch)
        } else if branch.ends_with("-final") {
            self.tag_final_branch(ctx, &branch)
        } else {
            self.tag_final(ctx, &branch)
        }
    }

    /// Tag from a final branch
    fn tag_final_branch(&self, ctx: &Context, branch: &str) -> Result<()> {
        // Parse the final branch name to get the base release info
        // release/apollo-errors@0.2.0-final -> release/apollo-errors@0.2.0
        let base_branch = branch
            .strip_suffix("-final")
            .ok_or_else(|| miette::miette!("Invalid final branch name: {}", branch))?;

        let info = ReleaseBranchInfo::parse(base_branch)
            .ok_or_else(|| miette::miette!("Invalid release branch name: {}", base_branch))?;

        // Check for uncommitted changes
        if git::has_uncommitted_changes(&*ctx.git)? {
            bail!("Working directory has uncommitted changes. Commit or stash them first.");
        }

        // Checkout the final branch
        ctx.git.checkout(branch)?;

        // Load workspace and extract bumped crates from git history
        let workspace = Workspace::load_from_metadata(ctx)?;
        let plan = self.create_plan_from_git(ctx, &workspace, &info)?;

        self.handle_tags(ctx, &workspace, &plan.releases, |release| {
            tag_name(&release.name, &release.new_version)
        })
    }

    /// Tag an RC release
    fn tag_rc(&self, ctx: &Context, branch: &str) -> Result<()> {
        // Parse the RC branch name to get the base release info
        // release/apollo-errors@0.2.0-rc -> release/apollo-errors@0.2.0
        let base_branch = branch
            .strip_suffix("-rc")
            .ok_or_else(|| miette::miette!("Invalid RC branch name: {}", branch))?;

        let info = ReleaseBranchInfo::parse(base_branch)
            .ok_or_else(|| miette::miette!("Invalid release branch name: {}", base_branch))?;

        if self.dry_run {
            println!(
                "{}",
                "[dry-run] Tags will be created locally but not pushed".yellow()
            );
            println!();
        }

        // Check for uncommitted changes
        if git::has_uncommitted_changes(&*ctx.git)? {
            bail!("Working directory has uncommitted changes. Commit or stash them first.");
        }

        // Checkout the RC branch
        ctx.git.checkout(branch)?;

        // Load workspace and extract bumped crates from git history
        let workspace = Workspace::load_from_metadata(ctx)?;
        let plan = self.create_plan_from_git(ctx, &workspace, &info)?;

        // Get the current RC number from the Cargo.toml version on the RC branch
        let current_rc = self.get_current_rc_number(ctx, &workspace, &info)?;

        println!(
            "Tagging RC.{} for release '{}'...",
            current_rc, info.branch_name
        );
        println!();

        // Create RC tags using handle_tags
        self.handle_tags(ctx, &workspace, &plan.releases, |release| {
            let rc_version = crate::version::make_rc_version(&release.new_version, current_rc);
            tag_name(&release.name, &rc_version)
        })
    }

    /// Tag a final release
    fn tag_final(&self, ctx: &Context, branch: &str) -> Result<()> {
        let info = ReleaseBranchInfo::parse(branch)
            .ok_or_else(|| miette::miette!("Invalid release branch name: {}", branch))?;

        if self.dry_run {
            println!(
                "{}",
                "[dry-run] Tags will be created locally but not pushed".yellow()
            );
            println!();
        }

        // Check for uncommitted changes
        if git::has_uncommitted_changes(&*ctx.git)? {
            bail!("Working directory has uncommitted changes. Commit or stash them first.");
        }

        // Checkout the release branch
        ctx.git.checkout(&info.branch_name)?;

        // Load workspace and extract bumped crates from git history
        let workspace = Workspace::load_from_metadata(ctx)?;
        let plan = self.create_plan_from_git(ctx, &workspace, &info)?;

        println!("Tagging final release for '{}'...", info.branch_name);
        println!();

        // Create final tags using handle_tags
        self.handle_tags(ctx, &workspace, &plan.releases, |release| {
            tag_name(&release.name, &release.new_version)
        })?;

        // Print next steps only if we pushed tags
        if self.push {
            println!();
            println!("Next steps:");
            println!("  1. Merge {} to main (reconciliation)", info.branch_name);
            println!("  2. Delete release branches after reconciliation");
        }

        Ok(())
    }

    /// Handle tag creation based on flags
    ///
    /// - Default: Create tags locally only (safe for CI pre-build)
    /// - `--push`: Create and push tags to remote
    fn handle_tags<F>(
        &self,
        ctx: &Context,
        _workspace: &Workspace,
        releases: &[CrateRelease],
        tag_fn: F,
    ) -> Result<()>
    where
        F: Fn(&CrateRelease) -> String,
    {
        let tags: Vec<String> = releases.iter().map(&tag_fn).collect();

        if self.push {
            // Create and push tags (skip any that already exist)
            println!("{}", "Creating and pushing tags:".bold());
            let mut any_created = false;
            for tag in &tags {
                if ctx.git.tag_exists(tag)? {
                    println!("  {} {}", tag.cyan(), "(already exists, skipped)".dimmed());
                } else {
                    println!("  {}", tag.cyan());
                    git::create_and_push_tag(&*ctx.git, tag, self.dry_run)?;
                    any_created = true;
                }
            }
            println!();
            if any_created {
                println!("{}", "Tags pushed successfully!".green().bold());
            } else {
                println!("{}", "All tags already exist, nothing to push.".yellow());
            }
        } else {
            // Create local tags for CI verification
            println!("{}", "Creating local tags:".bold());
            for tag in &tags {
                if ctx.git.tag_exists(tag)? {
                    println!("  {} {}", tag.cyan(), "(already exists)".dimmed());
                } else {
                    println!("  {}", tag.cyan());
                    ctx.git.create_tag(tag)?;
                }
            }

            println!();
            println!(
                "{}",
                "Ready for build. Use --push after CI passes."
                    .green()
                    .bold()
            );
        }

        Ok(())
    }

    /// Get the current RC number from the Cargo.toml version on the RC branch
    fn get_current_rc_number(
        &self,
        ctx: &Context,
        workspace: &Workspace,
        info: &ReleaseBranchInfo,
    ) -> Result<u32> {
        let workspace_root = ctx.workspace_root();
        let crate_info = workspace.get_crate(&info.primary_crate).ok_or_else(|| {
            miette::miette!("Crate '{}' not found in workspace", info.primary_crate)
        })?;

        let cargo_toml_path = workspace_root.join(&crate_info.path).join("Cargo.toml");
        let content = ctx.fs.read(&cargo_toml_path)?;

        // Parse version from Cargo.toml
        let re = Regex::new(r#"version\s*=\s*"([^"]+)""#)
            .map_err(|e| miette::miette!("Invalid regex: {}", e))?;

        let version_str = re
            .captures(&content)
            .and_then(|caps| caps.get(1))
            .map(|m| m.as_str())
            .ok_or_else(|| miette::miette!("Could not find version in Cargo.toml"))?;

        // Extract RC number from version like "0.2.0-rc.1"
        let rc_re =
            Regex::new(r"-rc\.(\d+)$").map_err(|e| miette::miette!("Invalid regex: {}", e))?;

        rc_re
            .captures(version_str)
            .and_then(|caps| caps.get(1))
            .and_then(|m| m.as_str().parse::<u32>().ok())
            .ok_or_else(|| {
                miette::miette!(
                    "Version '{}' does not appear to be an RC version (expected -rc.N suffix)",
                    version_str
                )
            })
    }

    /// Create release plan by extracting bumped crates from git history
    ///
    /// After the release PR is merged, all path dependencies have versions added,
    /// making them appear "pinned". We compare Cargo.toml versions against main
    /// to determine which crates were actually bumped.
    fn create_plan_from_git(
        &self,
        ctx: &Context,
        workspace: &Workspace,
        info: &ReleaseBranchInfo,
    ) -> Result<crate::release_plan::ReleasePlan> {
        // Compare current versions against origin/main to find bumped crates
        // Use origin/main because in CI, only the release branch is checked out locally
        create_release_plan_from_git(workspace, &info.primary_crate, &*ctx.git, "origin/main")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::fake::{
        FakeCargoOps, FakeFileOps, FakeGitOps, FakeGithubOps, FakeMetadataOps, FakeSemverOps,
    };
    use crate::services::CrateMeta;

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

    fn full_test_context(git: FakeGitOps, fs: FakeFileOps, metadata: FakeMetadataOps) -> Context {
        Context::test_with_all_fakes(
            git,
            FakeCargoOps::new(),
            FakeGithubOps::new(),
            fs,
            metadata,
            FakeSemverOps::new(),
        )
    }

    /// Git state for a release branch with `my-crate` bumped from 0.9.0 → 1.0.0.
    ///
    /// Sets up changed_files and show_file so that `create_release_plan_from_git`
    /// finds the bump when comparing against origin/main.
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
    fn test_tag_invalid_branch_name() {
        let git = FakeGitOps::new().with_current_branch("not-a-release-branch");
        let ctx = test_context(git);

        let cmd = TagCmd {
            branch: None,
            push: false,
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
    fn test_tag_invalid_rc_branch_name() {
        let git = FakeGitOps::new().with_current_branch("invalid-rc");
        let ctx = test_context(git);

        let cmd = TagCmd {
            branch: None,
            push: false,
            dry_run: false,
        };

        let result = cmd.run(&ctx);
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("Invalid"));
    }

    #[test]
    fn test_tag_invalid_final_branch_name() {
        let git = FakeGitOps::new().with_current_branch("invalid-final");
        let ctx = test_context(git);

        let cmd = TagCmd {
            branch: None,
            push: false,
            dry_run: false,
        };

        let result = cmd.run(&ctx);
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("Invalid"));
    }

    #[test]
    fn test_tag_creates_local_tags_for_final_release() {
        // tag final — creates the tag locally, does not push.
        let git = git_with_bumped_crate("release/my-crate@1.0.0");
        let ctx = full_test_context(git, FakeFileOps::new(), metadata_at("1.0.0"));

        let cmd = TagCmd {
            branch: Some("release/my-crate@1.0.0".to_string()),
            push: false,
            dry_run: false,
        };

        let result = cmd.run(&ctx);
        assert!(result.is_ok(), "expected Ok, got: {:?}", result);
    }

    #[test]
    fn test_tag_skips_already_existing_tag() {
        // If the tag already exists, command succeeds without creating a duplicate.
        let git = git_with_bumped_crate("release/my-crate@1.0.0")
            .with_tags(["my-crate@1.0.0"]);
        let ctx = full_test_context(git, FakeFileOps::new(), metadata_at("1.0.0"));

        let cmd = TagCmd {
            branch: Some("release/my-crate@1.0.0".to_string()),
            push: false,
            dry_run: false,
        };

        assert!(cmd.run(&ctx).is_ok());
    }

    #[test]
    fn test_tag_push_pushes_tags_to_remote() {
        // push=true — tags are both created and pushed.
        let git = git_with_bumped_crate("release/my-crate@1.0.0");
        let ctx = full_test_context(git, FakeFileOps::new(), metadata_at("1.0.0"));

        let cmd = TagCmd {
            branch: Some("release/my-crate@1.0.0".to_string()),
            push: true,
            dry_run: false,
        };

        let result = cmd.run(&ctx);
        assert!(result.is_ok(), "expected Ok, got: {:?}", result);
    }

    #[test]
    fn test_tag_rc_creates_rc_tags() {
        // tag_rc path — reads rc number from Cargo.toml and tags accordingly.
        let git = git_with_bumped_crate("release/my-crate@1.0.0-rc");
        let cargo_toml = "[package]\nname = \"my-crate\"\nversion = \"1.0.0-rc.1\"\n";
        let fs = FakeFileOps::with_files([("/test/workspace/crates/my-crate/Cargo.toml", cargo_toml)]);

        let ctx = full_test_context(git, fs, metadata_at("1.0.0-rc.1"));

        let cmd = TagCmd {
            branch: Some("release/my-crate@1.0.0-rc".to_string()),
            push: false,
            dry_run: false,
        };

        let result = cmd.run(&ctx);
        assert!(result.is_ok(), "expected Ok, got: {:?}", result);
    }

    #[test]
    fn test_tag_fails_when_no_version_bumps_found() {
        // create_release_plan_from_git bails when no Cargo.toml files changed.
        let git = FakeGitOps::new()
            .with_current_branch("release/my-crate@1.0.0")
            .with_branches(["release/my-crate@1.0.0"])
            .with_changed_files(["src/lib.rs"]); // no Cargo.toml
        let ctx = full_test_context(git, FakeFileOps::new(), metadata_at("1.0.0"));

        let cmd = TagCmd {
            branch: Some("release/my-crate@1.0.0".to_string()),
            push: false,
            dry_run: false,
        };

        let result = cmd.run(&ctx);
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("No version bumps found"));
    }
}
