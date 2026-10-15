//! Create the merge-back PR that merges the release branch into the trunk
//!
//! After a release is published, this command creates a PR to merge
//! the release branch back into the trunk, bringing version bumps and
//! changelog updates.
//!
//! The PR comes from `reconcile/{slug}`: the release branch with the trunk merged
//! in and the release's consumed changesets removed. A squash merge of the
//! release branch alone would keep any changeset the trunk gained after the fork,
//! such as the original of a cherry-picked fix, and the next release would
//! ship it again.

use crate::cmd::release::land;
use crate::cmd::release::manifest::ReleaseManifest;
use crate::cmd::release::start::ReleaseBranchInfo;
use crate::services::Context;
use crate::support::git;
use crate::support::release_settings::ReleaseSettings;
use clap::Args;
use colored::Colorize;
use miette::{Result, bail, miette};

/// Create the merge-back PR that merges the release branch into the trunk (CI only)
///
/// After tags are pushed and GitHub releases created, this command
/// creates a PR to merge the release branch back into the trunk.
#[derive(Args)]
pub(crate) struct MergeBackCmd {
    /// Release branch name (e.g. release/jolly-farmer)
    /// If not specified, detects from current git branch.
    pub branch: Option<String>,

    /// Dry-run mode: show what would happen without creating the PR
    #[arg(long)]
    pub dry_run: bool,
}

impl MergeBackCmd {
    pub(crate) fn run(&self, ctx: &Context) -> Result<()> {
        let branch = match &self.branch {
            Some(b) => b.clone(),
            None => ctx.git.current_branch()?,
        };

        let info = ReleaseBranchInfo::parse(&branch)
            .ok_or_else(|| miette!("Invalid release branch name: {}", branch))?;
        let reconcile_branch = info.reconcile_branch_name();
        let trunk = ReleaseSettings::load(ctx.workspace_root(), &*ctx.fs)?
            .branches
            .trunk;

        if self.dry_run {
            println!(
                "{}",
                "[dry-run] Preview mode - no PR will be created".yellow()
            );
            println!();
        }

        println!("Creating merge-back PR for: {}", info.branch_name.cyan());
        println!();

        // Check if PR already exists
        if let Some(pr_number) = ctx.github.pr_list(&trunk, &reconcile_branch)? {
            println!(
                "{} Merge-back PR #{} already exists",
                "✓".green(),
                pr_number
            );
            return Ok(());
        }

        if self.dry_run {
            println!(
                "{} Would create PR: {} → {trunk}",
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
        // The release app merges only work it produced: a branch it resumes must end
        // at a commit it recorded, or the PR goes to normal review.
        let vouched = created || land::is_recorded(ctx, &ctx.git.head_sha()?)?;

        // On a conflict, leave the checkout as it was found: CI runners are
        // discarded, so the conflict is resolved from a fresh checkout and a
        // re-run resumes from the pushed reconcile branch.
        git::ensure_git_user_configured(&*ctx.git)?;
        if let Err(merge_error) = ctx.git.merge(
            &format!("origin/{trunk}"),
            &format!("merge: origin/{trunk} into {reconcile_branch}"),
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
                "Merging origin/{trunk} into {reconcile_branch} conflicts in:\n  {files}\n\
                 The release is published; only its merge-back PR is missing. From any checkout:\n\
                 \n  git fetch origin\
                 \n  git switch -c {reconcile_branch} origin/{release}\
                 \n  git merge origin/{trunk}      # resolve the conflicts, then commit\
                 \n  git push -u origin {reconcile_branch}\
                 \n\nThen re-run `apollo-build-tools release ci merge-back {release}`, or the merge-back job.\n\
                 The PR then needs normal review, because the release app merges only commits it pushed.",
                files = conflicts.join("\n  "),
                release = info.branch_name,
            );
        }

        remove_consumed_changesets(ctx, &manifest)?;

        // Remove the release manifest so it doesn't land on the trunk — it was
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
            ctx.git.commit_empty("chore: trigger CI for merge-back")?;
        }
        ctx.git.push(false)?;
        println!();

        // Create the PR
        // Use chore(reconcile) prefix so PR checks skip validation
        let title = format!(
            "chore(reconcile): {} v{} release",
            manifest.primary_crate, manifest.version
        );

        let merging = if vouched {
            format!(
                "The release app squash-merges this PR once {trunk}'s required checks pass on the commit it pushed. If anyone else pushes to this branch, the PR needs normal review and merge instead."
            )
        } else {
            "This branch has commits the release app didn't push, so it won't merge this PR: review and merge it.".to_string()
        };
        let body = format!(
            r#"## Summary

Merge-back PR that brings the release branch back into {trunk} after publishing.

This brings:
- Version bumps to {}
- Updated CHANGELOG.md with rolled-up entries
- Any hotfixes applied during the release

{trunk} is already merged into this branch, and the changesets the release consumed are removed.

## Merging

{merging} If {trunk} has moved on and the PR conflicts, merge {trunk} into this branch again and resolve the conflicts there."#,
            manifest.version
        );

        let pr_url = ctx
            .github
            .pr_create(&trunk, &reconcile_branch, &title, &body)?;

        // Push an empty commit to trigger CI on the new PR
        println!("  Triggering CI with empty commit...");
        git::ensure_git_user_configured(&*ctx.git)?;
        ctx.git.commit_empty("chore: trigger CI")?;
        ctx.git.push(false)?;
        if vouched {
            land::record_commit(ctx, &ctx.git.head_sha()?)?;
        }

        println!();
        println!("{}", "Merge-back PR created!".green().bold());
        println!("  {}", pr_url.cyan());
        if !vouched {
            println!(
                "  {reconcile_branch} has commits the release app didn't push, so the PR needs normal review and merge."
            );
        }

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

/// Delete the release's consumed changesets that the merge brought back from the trunk.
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
    fn test_merge_back_invalid_branch_name() {
        let git = FakeGitOps::new().with_current_branch("not-a-release-branch");
        let ctx = test_context(git, FakeGithubOps::new());

        let cmd = MergeBackCmd {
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
    fn test_merge_back_pr_already_exists() {
        let git = FakeGitOps::new().with_current_branch("release/my-crate@1.0.0");
        // Return a PR number indicating PR already exists
        let github = FakeGithubOps::new().with_pr_list_result(123);
        let ctx = test_context(git, github);

        let cmd = MergeBackCmd {
            branch: None,
            dry_run: false,
        };

        // Should succeed without creating a new PR
        let result = cmd.run(&ctx);
        assert!(result.is_ok());
    }

    #[test]
    fn test_merge_back_dry_run() {
        let git = FakeGitOps::new().with_current_branch("release/my-crate@1.0.0");
        // No PR exists (None is the default)
        let github = FakeGithubOps::new();
        let ctx = test_context(git, github);

        let cmd = MergeBackCmd {
            branch: None,
            dry_run: true,
        };

        // Should succeed without creating PR in dry-run mode
        let result = cmd.run(&ctx);
        assert!(result.is_ok());
    }

    #[test]
    fn test_merge_back_with_explicit_branch() {
        let git = FakeGitOps::new().with_current_branch("main");
        // Return a PR number indicating PR already exists
        let github = FakeGithubOps::new().with_pr_list_result(456);
        let ctx = test_context(git, github);

        let cmd = MergeBackCmd {
            branch: Some("release/other-crate@2.0.0".to_string()),
            dry_run: false,
        };

        // Should use the explicit branch instead of current branch
        let result = cmd.run(&ctx);
        assert!(result.is_ok());
    }

    #[test]
    fn test_merge_back_creates_pr_when_none_exists() {
        let manifest_json = r#"{"branch":"release/my-crate@1.0.0","primary_crate":"my-crate","version":"1.0.0","releases":[{"name":"my-crate","version":"1.0.0"}]}"#;
        let git = FakeGitOps::new()
            .with_current_branch("release/my-crate@1.0.0")
            .with_branches(["release/my-crate@1.0.0"])
            .with_file_content("release/my-crate@1.0.0", ".release.json", manifest_json);
        let git_ref = git.clone();
        let github = FakeGithubOps::new();
        let github_ref = github.clone();
        let fs = FakeFileOps::with_files([("/test/workspace/.release.json", manifest_json)]);
        let ctx = test_context_with_fs(git, github, fs);

        let cmd = MergeBackCmd {
            branch: None,
            dry_run: false,
        };

        let result = cmd.run(&ctx);
        assert!(result.is_ok(), "PR creation should succeed: {:?}", result);
        let (method, path, body) = github_ref.api_writes().pop().expect("a recorded commit");
        assert_eq!(
            (method, path.as_str()),
            (
                crate::services::WriteMethod::Post,
                "repos/test/repo/check-runs"
            )
        );
        let body = body.unwrap();
        assert_eq!(body["name"], "Release: merge-back");
        assert_eq!(body["head_sha"], git_ref.head_sha().unwrap());
    }

    #[test]
    fn test_merge_back_removes_consumed_changesets_main_still_carries() {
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

        MergeBackCmd {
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

    /// Runs merge-back for `release/my-crate@1.0.0` when origin already has
    /// `reconcile/my-crate@1.0.0`, whose head carries `record`. Returns the GitHub fake.
    fn merge_back_resuming(record: serde_json::Value) -> FakeGithubOps {
        let manifest_json = r#"{"branch":"release/my-crate@1.0.0","primary_crate":"my-crate","version":"1.0.0","releases":[{"name":"my-crate","version":"1.0.0"}]}"#;
        let git = FakeGitOps::new()
            .with_current_branch("release/my-crate@1.0.0")
            .with_branches(["release/my-crate@1.0.0"])
            .with_remote_branches(["reconcile/my-crate@1.0.0"])
            .with_file_content("release/my-crate@1.0.0", ".release.json", manifest_json);
        let resumed_head = git.head_sha().unwrap();
        let github = FakeGithubOps::new().with_api_response(
            format!(
                "repos/test/repo/commits/{resumed_head}/check-runs?check_name=Release:%20merge-back"
            ),
            serde_json::json!({ "check_runs": record }),
        );
        let github_ref = github.clone();
        let fs = FakeFileOps::with_files([
            ("/test/workspace/.release.json", manifest_json),
            (
                "/test/workspace/.build-tools/config.toml",
                "version = 1\n[actors.release-app]\nlogin = \"apollo-marvin[bot]\"\nbypass = { app = \"apollo-marvin\", id = 1 }\n",
            ),
        ]);
        let ctx = test_context_with_fs(git, github, fs);

        MergeBackCmd {
            branch: None,
            dry_run: false,
        }
        .run(&ctx)
        .unwrap();

        github_ref
    }

    #[test]
    fn test_merge_back_resuming_a_branch_someone_else_pushed_records_nothing() {
        let github = merge_back_resuming(serde_json::json!([]));

        assert!(github.api_writes().is_empty());
        let prs = github.created_prs();
        assert_eq!(prs.len(), 1);
        let body = &prs[0].3;
        assert!(body.contains(
            "This branch has commits the release app didn't push, so it won't merge this PR: review and merge it."
        ));
        assert!(!body.contains("squash-merges"));
    }

    #[test]
    fn test_merge_back_resuming_its_own_recorded_branch_records_the_new_head() {
        let github = merge_back_resuming(serde_json::json!([{
            "name": "Release: merge-back",
            "app": { "slug": "apollo-marvin" },
            "conclusion": "success",
        }]));
        let writes = github.api_writes();

        assert!(github.created_prs()[0].3.contains("squash-merges this PR"));
        assert_eq!(writes.len(), 1);
        assert_eq!(writes[0].1, "repos/test/repo/check-runs");
    }
}
