//! Create reconciliation PR to merge release branch into main
//!
//! After a release is published, this command creates a PR to merge
//! the release branch back into main, bringing version bumps and
//! changelog updates.
//!
//! The PR comes from `reconcile/{slug}`: the release branch with main merged
//! in and the release's consumed changesets removed. A squash merge of the
//! release branch alone would keep any changeset main gained after the fork,
//! such as the original of a cherry-picked fix, and the next release would
//! ship it again.

use crate::cmd::release::manifest::ReleaseManifest;
use crate::cmd::release::start::ReleaseBranchInfo;
use crate::services::Context;
use crate::support::git;
use clap::Args;
use colored::Colorize;
use miette::{Result, bail, miette};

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
            .ok_or_else(|| miette!("Invalid release branch name: {}", branch))?;
        let reconcile_branch = info.reconcile_branch_name();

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
        if let Some(pr_number) = ctx.github.pr_list("main", &reconcile_branch)? {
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
                reconcile_branch
            );
            return Ok(());
        }

        if git::has_uncommitted_changes(&*ctx.git)? {
            bail!("Working directory has uncommitted changes. Commit or stash them first.");
        }

        let manifest = ReleaseManifest::read_at(&*ctx.git, &info.branch_name)?
            .ok_or_else(|| miette!("No .release.json found on branch '{}'", info.branch_name))?;

        let created = checkout_reconcile_branch(ctx, &info, &reconcile_branch)?;

        // On a conflict, leave the checkout as it was found: CI runners are
        // discarded, so the conflict is resolved from a fresh checkout and a
        // re-run resumes from the pushed reconcile branch.
        git::ensure_git_user_configured(&*ctx.git)?;
        if let Err(merge_error) = ctx.git.merge(
            "origin/main",
            &format!("merge: origin/main into {reconcile_branch}"),
        ) {
            let conflicts = ctx.git.conflicted_paths()?;
            if conflicts.is_empty() {
                // Git refused to start the merge, so there is nothing to
                // abort. Cleanup is best-effort so git's own error survives.
                let _ = leave_reconcile_branch(ctx, &info, &reconcile_branch, created);
                return Err(merge_error);
            }
            ctx.git.merge_abort()?;
            leave_reconcile_branch(ctx, &info, &reconcile_branch, created)?;
            bail!(
                "Merging origin/main into {reconcile_branch} conflicts in:\n  {files}\n\
                 The release is published; only its merge-back PR is missing. From any checkout:\n\
                 \n  git fetch origin\
                 \n  git switch -c {reconcile_branch} origin/{release}\
                 \n  git merge origin/main      # resolve the conflicts, then commit\
                 \n  git push -u origin {reconcile_branch}\
                 \n\nThen re-run `apollo-build-tools release reconcile {release}`, or the merge-back job.",
                files = conflicts.join("\n  "),
                release = info.branch_name,
            );
        }

        remove_consumed_changesets(ctx, &manifest)?;

        // Remove the release manifest so it doesn't land on main — it was
        // only needed during the release.
        ReleaseManifest::delete(ctx)?;

        // Update Cargo.lock now that tags are pushed and stable.
        // This ensures the lockfile has valid git SHAs that won't change.
        println!("{}", "Updating Cargo.lock:".bold());
        ctx.cargo.update_lockfile()?;

        // Commit and push. If the lockfile, manifest or changeset removal
        // produced changes, commit them. Otherwise create an empty commit to
        // ensure CI runs on the PR.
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
            manifest.primary_crate, manifest.version
        );

        let body = format!(
            r#"## Summary

Reconciliation PR to merge the release branch back into main after publishing.

This brings:
- Version bumps to {}
- Updated CHANGELOG.md with rolled-up entries
- Any hotfixes applied during the release

Main is already merged into this branch, and the changesets the release consumed are removed.

## Review

Squash-merge this PR. If main has moved on and the PR conflicts, merge main into this branch again and resolve the conflicts there."#,
            manifest.version
        );

        let pr_url = ctx
            .github
            .pr_create("main", &reconcile_branch, &title, &body)?;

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

/// Check out the reconcile branch, resuming one pushed after a conflict was
/// resolved by hand. Returns whether the branch was created by this call.
fn checkout_reconcile_branch(
    ctx: &Context,
    info: &ReleaseBranchInfo,
    reconcile_branch: &str,
) -> Result<bool> {
    if ctx.git.branch_exists(reconcile_branch)? {
        ctx.git.checkout(reconcile_branch)?;
        Ok(false)
    } else if ctx.git.remote_branch_exists(reconcile_branch)? {
        ctx.git.fetch_branch(reconcile_branch)?;
        ctx.git.checkout(reconcile_branch)?;
        Ok(false)
    } else {
        ctx.git.checkout(&info.branch_name)?;
        ctx.git.create_branch(reconcile_branch)?;
        Ok(true)
    }
}

/// Return to the release branch, deleting the reconcile branch if this run
/// created it.
fn leave_reconcile_branch(
    ctx: &Context,
    info: &ReleaseBranchInfo,
    reconcile_branch: &str,
    created: bool,
) -> Result<()> {
    ctx.git.checkout(&info.branch_name)?;
    if created {
        ctx.git.delete_branch(reconcile_branch)?;
    }
    Ok(())
}

/// Delete the release's consumed changesets that the merge brought back from main.
fn remove_consumed_changesets(ctx: &Context, manifest: &ReleaseManifest) -> Result<()> {
    for changeset in &manifest.consumed_changesets {
        let path = ctx.workspace_root().join(changeset);
        if ctx.fs.exists(&path) {
            ctx.fs.remove_file(&path)?;
            println!("  Removed consumed changeset {}", changeset.cyan());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::FileOps;
    use crate::services::GitOps;
    use crate::services::fake::{
        FakeCargoOps, FakeFileOps, FakeGitOps, FakeGithubOps, FakeMetadataOps, FakeSemverOps,
    };
    use std::path::Path;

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
        let manifest_json = r#"{"branch":"release/my-crate@1.0.0","primary_crate":"my-crate","version":"1.0.0","releases":[{"name":"my-crate","version":"1.0.0"}]}"#;
        let git = FakeGitOps::new()
            .with_current_branch("release/my-crate@1.0.0")
            .with_branches(["release/my-crate@1.0.0"])
            .with_file_content("release/my-crate@1.0.0", ".release.json", manifest_json);
        let github = FakeGithubOps::new();
        let fs = FakeFileOps::with_files([("/test/workspace/.release.json", manifest_json)]);
        let ctx = test_context_with_fs(git, github, fs);

        let cmd = ReconcileCmd {
            branch: None,
            dry_run: false,
        };

        let result = cmd.run(&ctx);
        assert!(result.is_ok(), "PR creation should succeed: {:?}", result);
    }

    #[test]
    fn test_reconcile_removes_consumed_changesets_main_still_carries() {
        let manifest_json = r#"{"branch":"release/my-crate@1.0.0","primary_crate":"my-crate","version":"1.0.0","releases":[{"name":"my-crate","version":"1.0.0"}],"consumed_changesets":["crates/my-crate/changesets/fix-one.md","crates/my-crate/changesets/add-thing.md"]}"#;
        let git = FakeGitOps::new()
            .with_current_branch("release/my-crate@1.0.0")
            .with_branches(["release/my-crate@1.0.0"])
            .with_file_content("release/my-crate@1.0.0", ".release.json", manifest_json);
        let git_ref = git.clone();
        let fs = FakeFileOps::with_files([
            ("/test/workspace/.release.json", manifest_json),
            (
                "/test/workspace/crates/my-crate/changesets/fix-one.md",
                "---\ntype: fix\ndescription: fix one\n---\n",
            ),
            (
                "/test/workspace/crates/my-crate/changesets/unreleased.md",
                "---\ntype: feat\ndescription: not in this release\n---\n",
            ),
        ]);
        let fs_ref = fs.clone();
        let ctx = test_context_with_fs(git, FakeGithubOps::new(), fs);

        ReconcileCmd {
            branch: None,
            dry_run: false,
        }
        .run(&ctx)
        .unwrap();

        let changesets = Path::new("/test/workspace/crates/my-crate/changesets");
        assert!(!fs_ref.exists(&changesets.join("fix-one.md")));
        assert!(fs_ref.exists(&changesets.join("unreleased.md")));
        assert!(!fs_ref.exists(Path::new("/test/workspace/.release.json")));
        assert_eq!(
            git_ref.current_branch().unwrap(),
            "reconcile/my-crate@1.0.0"
        );
        assert!(
            git_ref
                .commits()
                .contains(&"merge: origin/main into reconcile/my-crate@1.0.0".to_string())
        );
    }
}
