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
        let workspace = Workspace::load_with_context(ctx)?;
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
        let workspace = Workspace::load_with_context(ctx)?;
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
        let workspace = Workspace::load_with_context(ctx)?;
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
    /// making them appear "pinned". We need to look at the diff between main and
    /// the release branch to determine which crates were actually bumped.
    fn create_plan_from_git(
        &self,
        ctx: &Context,
        workspace: &Workspace,
        info: &ReleaseBranchInfo,
    ) -> Result<crate::release_plan::ReleasePlan> {
        // Get the diff between origin/main and the current branch
        // This shows all changes on the release branch, including version bumps
        // Use origin/main because in CI, only the release branch is checked out locally
        let release_diff = ctx.git.diff("origin/main")?;

        // Create release plan from the git diff (extracts actual bumped crates)
        create_release_plan_from_git(workspace, &info.primary_crate, &release_diff)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::fake::{
        FakeCargoOps, FakeFileOps, FakeGitOps, FakeGithubOps, FakeMetadataOps, FakeSemverOps,
    };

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
}
