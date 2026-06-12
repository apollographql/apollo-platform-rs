//! Create reconciliation PR to merge release branch into main
//!
//! After a release is published, this command creates a PR to merge
//! the release branch back into main, bringing version bumps and
//! changelog updates.

use crate::cmd::release::manifest::ReleaseManifest;
use crate::cmd::release::start::ReleaseBranchInfo;
use crate::services::Context;
use crate::support::git;
use clap::Args;
use colored::Colorize;
use miette::{Result, bail};

/// Create reconciliation PR to merge release branch into main (CI only)
///
/// After tags are pushed and GitHub releases created, this command
/// creates a PR to merge the release branch back into main.
#[derive(Args)]
pub(crate) struct ReconcileCmd {
    /// Release branch name (e.g., release/apollo-errors@0.2.0)
    /// If not specified, detects from current git branch.
    pub branch: Option<String>,

    /// Dry-run mode: show what would happen without creating the PR
    #[arg(long)]
    pub dry_run: bool,
}

impl ReconcileCmd {
    pub(crate) fn run(&self, ctx: &Context) -> Result<()> {
        let branch = match &self.branch {
            Some(b) => b.clone(),
            None => ctx.git.current_branch()?,
        };

        let info = ReleaseBranchInfo::parse(&branch)
            .ok_or_else(|| miette::miette!("Invalid release branch name: {}", branch))?;

        if self.dry_run {
            println!(
                "{}",
                "[dry-run] Preview mode - no PR will be created".yellow()
            );
            println!();
        }

        println!(
            "Creating reconciliation PR for: {}",
            info.branch_name.cyan()
        );
        println!();

        // Check if PR already exists
        if let Some(pr_number) = ctx.github.pr_list("main", &info.branch_name)? {
            println!(
                "{} Reconciliation PR #{} already exists",
                "✓".green(),
                pr_number
            );
            return Ok(());
        }

        if self.dry_run {
            println!(
                "{} Would create PR: {} → main",
                "[dry-run]".yellow(),
                info.branch_name
            );
            return Ok(());
        }

        // Ensure we're on the release branch and it's clean
        ctx.git.checkout(&info.branch_name)?;
        if git::has_uncommitted_changes(&*ctx.git)? {
            bail!("Working directory has uncommitted changes. Commit or stash them first.");
        }

        // Load manifest for primary_crate/version before deleting it.
        let manifest = ReleaseManifest::read(ctx)?.ok_or_else(|| {
            miette::miette!("No .release.json found on branch '{}'", info.branch_name)
        })?;
        let full_info = ReleaseBranchInfo::from_manifest(&info.branch_name, &manifest)?;

        // Remove the release manifest before opening the reconciliation PR so
        // it doesn't land on main — it was only needed during the release.
        ReleaseManifest::delete(ctx)?;

        // Update Cargo.lock now that tags are pushed and stable.
        // This ensures the lockfile has valid git SHAs that won't change.
        println!("{}", "Updating Cargo.lock:".bold());
        ctx.cargo.update_lockfile()?;

        // Commit and push. If either the lockfile or manifest removal produced
        // changes, commit them. Otherwise create an empty commit to ensure CI
        // runs on the PR.
        if git::has_uncommitted_changes(&*ctx.git)? {
            ctx.git.add_all()?;
            ctx.git.commit("chore: update Cargo.lock after release")?;
        } else {
            ctx.git
                .commit_empty("chore: trigger CI for reconciliation")?;
        }
        ctx.git.push(false)?;
        println!();

        // Create the PR
        // Use chore(reconcile) prefix so PR checks skip validation
        let title = format!(
            "chore(reconcile): {} v{} release",
            full_info.primary_crate, full_info.version
        );

        let body = format!(
            r#"## Summary

Reconciliation PR to merge the release branch back into main after publishing.

This brings:
- Version bumps to {}
- Updated CHANGELOG.md with rolled-up entries
- Any hotfixes applied during the release

## Review

This PR should be a fast-forward merge or have minimal conflicts.
If there are conflicts, resolve them carefully to preserve both main and release changes."#,
            full_info.version
        );

        let pr_url = ctx
            .github
            .pr_create("main", &info.branch_name, &title, &body)?;

        // Push an empty commit to trigger CI on the new PR
        println!("  Triggering CI with empty commit...");
        git::ensure_git_user_configured(&*ctx.git)?;
        ctx.git.commit_empty("chore: trigger CI")?;
        ctx.git.push(false)?;

        println!();
        println!("{}", "Reconciliation PR created!".green().bold());
        println!("  {}", pr_url.cyan());

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::fake::{
        FakeCargoOps, FakeFileOps, FakeGitOps, FakeGithubOps, FakeMetadataOps, FakeSemverOps,
    };

    fn test_context(git: FakeGitOps, github: FakeGithubOps) -> Context {
        Context::test_with_all_fakes(
            git,
            FakeCargoOps::new(),
            github,
            FakeFileOps::new(),
            FakeMetadataOps::new(),
            FakeSemverOps::new(),
        )
    }

    fn test_context_with_fs(git: FakeGitOps, github: FakeGithubOps, fs: FakeFileOps) -> Context {
        Context::test_with_all_fakes(
            git,
            FakeCargoOps::new(),
            github,
            fs,
            FakeMetadataOps::new(),
            FakeSemverOps::new(),
        )
    }

    #[test]
    fn test_reconcile_invalid_branch_name() {
        let git = FakeGitOps::new().with_current_branch("not-a-release-branch");
        let ctx = test_context(git, FakeGithubOps::new());

        let cmd = ReconcileCmd {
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
    fn test_reconcile_pr_already_exists() {
        let git = FakeGitOps::new().with_current_branch("release/my-crate@1.0.0");
        // Return a PR number indicating PR already exists
        let github = FakeGithubOps::new().with_pr_list_result(123);
        let ctx = test_context(git, github);

        let cmd = ReconcileCmd {
            branch: None,
            dry_run: false,
        };

        // Should succeed without creating a new PR
        let result = cmd.run(&ctx);
        assert!(result.is_ok());
    }

    #[test]
    fn test_reconcile_dry_run() {
        let git = FakeGitOps::new().with_current_branch("release/my-crate@1.0.0");
        // No PR exists (None is the default)
        let github = FakeGithubOps::new();
        let ctx = test_context(git, github);

        let cmd = ReconcileCmd {
            branch: None,
            dry_run: true,
        };

        // Should succeed without creating PR in dry-run mode
        let result = cmd.run(&ctx);
        assert!(result.is_ok());
    }

    #[test]
    fn test_reconcile_with_explicit_branch() {
        let git = FakeGitOps::new().with_current_branch("main");
        // Return a PR number indicating PR already exists
        let github = FakeGithubOps::new().with_pr_list_result(456);
        let ctx = test_context(git, github);

        let cmd = ReconcileCmd {
            branch: Some("release/other-crate@2.0.0".to_string()),
            dry_run: false,
        };

        // Should use the explicit branch instead of current branch
        let result = cmd.run(&ctx);
        assert!(result.is_ok());
    }

    #[test]
    fn test_reconcile_creates_pr_when_none_exists() {
        let git = FakeGitOps::new()
            .with_current_branch("release/my-crate@1.0.0")
            .with_branches(["release/my-crate@1.0.0"]);
        let github = FakeGithubOps::new();
        let manifest_json = r#"{"branch":"release/my-crate@1.0.0","primary_crate":"my-crate","version":"1.0.0","releases":[{"name":"my-crate","version":"1.0.0"}]}"#;
        let fs = FakeFileOps::with_files([("/test/workspace/.release.json", manifest_json)]);
        let ctx = test_context_with_fs(git, github, fs);

        let cmd = ReconcileCmd {
            branch: None,
            dry_run: false,
        };

        let result = cmd.run(&ctx);
        assert!(result.is_ok(), "PR creation should succeed: {:?}", result);
    }
}
