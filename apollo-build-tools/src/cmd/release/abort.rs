//! Abort an in-progress release
//!
//! Deletes all branches associated with a release (main, RC, and prep).
//! Any open PRs will be automatically closed by GitHub when their branches are deleted.

use crate::cmd::release::start::ReleaseBranchInfo;
use crate::services::Context;
use crate::support::release_settings::ReleaseSettings;
use clap::Args;
use miette::{IntoDiagnostic, Result, bail};
use std::collections::HashSet;
use std::io::IsTerminal;

/// Abort an in-progress release by deleting all associated branches
#[derive(Args)]
pub(crate) struct AbortCmd {
    /// Release branch name (e.g. release/jolly-farmer)
    pub branch: Option<String>,

    /// Dry-run mode: show what would be deleted without making changes
    #[arg(long)]
    pub dry_run: bool,
}

impl AbortCmd {
    pub(crate) fn run(&self, ctx: &Context) -> Result<()> {
        if std::io::stdin().is_terminal() {
            self.run_interactive(ctx)
        } else {
            self.run_non_interactive(ctx)
        }
    }

    fn run_interactive(&self, ctx: &Context) -> Result<()> {
        use cliclack::{confirm, intro, log, outro, outro_cancel, spinner};

        let branch = match &self.branch {
            Some(b) => b.clone(),
            None => match self.select_release_branch(ctx)? {
                Some(b) => b,
                None => {
                    bail!("No branch specified. Usage: release abort <BRANCH>");
                }
            },
        };

        let info = ReleaseBranchInfo::parse(&branch)
            .ok_or_else(|| miette::miette!("Invalid release branch name: {}", branch))?;

        intro(format!("Abort Release: {}", info.branch_name)).into_diagnostic()?;

        if self.dry_run {
            log::warning("[dry-run] No changes will be made").into_diagnostic()?;
        }

        let rc_branch = info.rc_branch_name();
        let prep_branch = info.prep_branch_name();

        // Check current branch
        let current = ctx.git.current_branch()?;
        if current == info.branch_name || current == rc_branch || current == prep_branch {
            let trunk = ReleaseSettings::load(ctx.workspace_root(), &*ctx.fs)?
                .branches
                .trunk;
            let default_branch = if ctx.git.branch_exists(&trunk)? {
                trunk
            } else {
                outro_cancel(format!(
                    "Currently on release branch '{}'. Please checkout a different branch first.",
                    current
                ))
                .into_diagnostic()?;
                return Ok(());
            };

            if !self.dry_run {
                let sp = spinner();
                sp.start(format!("Switching to {}...", default_branch));
                ctx.git.checkout(&default_branch)?;
                sp.stop(format!("Switched to {}", default_branch));
            }
        }

        // Collect branches to delete with their status
        let branches_to_delete = vec![
            (&info.branch_name, "main release branch"),
            (&rc_branch, "RC branch"),
            (&prep_branch, "prep branch"),
        ];

        log::info("Branches to delete:").into_diagnostic()?;

        for (branch, description) in &branches_to_delete {
            let local_exists = ctx.git.branch_exists(branch)?;
            let remote_exists = ctx.git.remote_branch_exists(branch)?;

            if !local_exists && !remote_exists {
                println!("   {} ({}) - not found", branch, description);
            } else {
                let location = match (local_exists, remote_exists) {
                    (true, true) => "local + remote",
                    (true, false) => "local only",
                    (false, true) => "remote only",
                    _ => "",
                };
                println!("   {} ({}) - {}", branch, description, location);
            }
        }
        println!();

        if self.dry_run {
            outro("Dry run complete - no branches were deleted").into_diagnostic()?;
            return Ok(());
        }

        // Confirm deletion
        let proceed = confirm("Delete these branches?")
            .initial_value(false)
            .interact()
            .into_diagnostic()?;

        if !proceed {
            outro_cancel("Abort cancelled").into_diagnostic()?;
            return Ok(());
        }

        // Delete branches
        let sp = spinner();
        sp.start("Deleting branches...");

        let (deleted, failures) = Self::delete_branches(ctx, &branches_to_delete)?;

        sp.stop(format!("Deleted {} branches", deleted));

        for (branch, reason) in &failures {
            log::warning(format!("Failed to delete {}: {}", branch, reason)).into_diagnostic()?;
        }

        if failures.is_empty() {
            outro("Release aborted. Any open PRs have been automatically closed by GitHub.")
                .into_diagnostic()?;
        } else {
            outro_cancel(format!(
                "Release partially aborted: {} branch(es) could not be deleted (see warnings above).",
                failures.len()
            ))
            .into_diagnostic()?;
        }

        Ok(())
    }

    fn run_non_interactive(&self, ctx: &Context) -> Result<()> {
        let branch = self
            .branch
            .as_ref()
            .ok_or_else(|| miette::miette!("Branch name required in non-interactive mode"))?;

        let info = ReleaseBranchInfo::parse(branch)
            .ok_or_else(|| miette::miette!("Invalid release branch name: {}", branch))?;

        println!("Aborting release: {}", info.branch_name);

        let rc_branch = info.rc_branch_name();
        let prep_branch = info.prep_branch_name();

        // Check current branch
        let current = ctx.git.current_branch()?;
        if current == info.branch_name || current == rc_branch || current == prep_branch {
            let trunk = ReleaseSettings::load(ctx.workspace_root(), &*ctx.fs)?
                .branches
                .trunk;
            let default_branch = if ctx.git.branch_exists(&trunk)? {
                trunk
            } else {
                bail!(
                    "Currently on release branch '{}'. Please checkout a different branch first.",
                    current
                );
            };

            if !self.dry_run {
                ctx.git.checkout(&default_branch)?;
            }
        }

        let branches_to_delete = vec![
            (&info.branch_name, "main release branch"),
            (&rc_branch, "RC branch"),
            (&prep_branch, "prep branch"),
        ];

        for (branch, description) in &branches_to_delete {
            let local_exists = ctx.git.branch_exists(branch)?;
            let remote_exists = ctx.git.remote_branch_exists(branch)?;

            if !local_exists && !remote_exists {
                println!("  {} ({}) - not found", branch, description);
                continue;
            }

            if self.dry_run {
                println!("[dry-run] Would delete {} ({})", branch, description);
            } else {
                print!("  {} ({})... ", branch, description);

                let errors = Self::attempt_delete(ctx, branch, local_exists, remote_exists);
                if errors.is_empty() {
                    println!("deleted");
                } else {
                    println!("failed ({})", errors.join("; "));
                }
            }
        }

        if !self.dry_run {
            println!();
            println!("Release aborted!");
        }

        Ok(())
    }

    /// Deletes each branch that exists locally or remotely, returning how many
    /// were fully deleted and a description of any failures.
    fn delete_branches(
        ctx: &Context,
        branches_to_delete: &[(&String, &str)],
    ) -> Result<(usize, Vec<(String, String)>)> {
        let mut deleted = 0;
        let mut failures: Vec<(String, String)> = Vec::new();

        for (branch, description) in branches_to_delete {
            let local_exists = ctx.git.branch_exists(branch)?;
            let remote_exists = ctx.git.remote_branch_exists(branch)?;

            if !local_exists && !remote_exists {
                continue;
            }

            let errors = Self::attempt_delete(ctx, branch, local_exists, remote_exists);
            if errors.is_empty() {
                deleted += 1;
            } else {
                failures.push((format!("{} ({})", branch, description), errors.join("; ")));
            }
        }

        Ok((deleted, failures))
    }

    /// Deletes a branch locally and/or remotely, returning a description of any
    /// failures (e.g. a branch protection rule rejecting the remote delete)
    /// instead of swallowing them.
    fn attempt_delete(
        ctx: &Context,
        branch: &str,
        local_exists: bool,
        remote_exists: bool,
    ) -> Vec<String> {
        let mut errors = Vec::new();

        if local_exists && let Err(e) = ctx.git.delete_branch(branch) {
            errors.push(format!("local: {}", e));
        }

        if remote_exists && let Err(e) = ctx.git.delete_remote_branch(branch, false) {
            errors.push(format!("remote: {}", e));
        }

        errors
    }

    /// Select a release branch to abort
    fn select_release_branch(&self, ctx: &Context) -> Result<Option<String>> {
        use cliclack::spinner;

        let sp = spinner();
        sp.start("Fetching release branches...");

        let _ = ctx.git.fetch();

        let local_branches = ctx.git.branches("release/*")?;
        let remote_branches = ctx.git.remote_branches("release/*")?;

        let mut branches: HashSet<String> = HashSet::new();
        for branch in local_branches.into_iter().chain(remote_branches) {
            if !branch.ends_with("-rc") && !branch.ends_with("-prep") {
                branches.insert(branch);
            }
        }

        if branches.is_empty() {
            sp.stop("No release branches found");
            bail!("No release branches found.");
        }

        let mut branches: Vec<_> = branches.into_iter().collect();
        branches.sort();

        sp.stop(format!("Found {} release branches", branches.len()));

        // Build select options
        let mut selector = cliclack::select("Select a release to abort");

        for branch in &branches {
            selector = selector.item(branch.clone(), branch, "");
        }

        let selected: String = selector.interact().into_diagnostic()?;
        Ok(Some(selected))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::GitOps;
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
    fn test_abort_invalid_branch_name() {
        let git = FakeGitOps::new().with_current_branch("main");
        let ctx = test_context(git);

        let cmd = AbortCmd {
            branch: Some("not-a-release-branch".to_string()),
            dry_run: false,
        };

        let result = cmd.run_non_interactive(&ctx);
        assert!(result.is_err());
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("Invalid release branch")
        );
    }

    #[test]
    fn test_abort_dry_run_no_branches_exist() {
        let git = FakeGitOps::new().with_current_branch("main");
        let ctx = test_context(git);

        let cmd = AbortCmd {
            branch: Some("release/my-crate@1.0.0".to_string()),
            dry_run: true,
        };

        let result = cmd.run_non_interactive(&ctx);
        assert!(result.is_ok());
    }

    #[test]
    fn test_abort_dry_run_branches_exist() {
        let git = FakeGitOps::new()
            .with_current_branch("main")
            .with_branches(vec!["release/my-crate@1.0.0", "release/my-crate@1.0.0-rc"]);
        let ctx = test_context(git);

        let cmd = AbortCmd {
            branch: Some("release/my-crate@1.0.0".to_string()),
            dry_run: true,
        };

        let result = cmd.run_non_interactive(&ctx);
        assert!(result.is_ok());
    }

    #[test]
    fn test_delete_branches_reports_mixed_outcomes() {
        let git = FakeGitOps::new()
            .with_current_branch("main")
            .with_remote_branches(vec!["release/a", "release/b"])
            .with_protected_remote_branches(vec!["release/b"]);
        let ctx = test_context(git);

        let a = "release/a".to_string();
        let b = "release/b".to_string();
        let c = "release/c".to_string();

        let branches_to_delete: Vec<(&String, &str)> =
            vec![(&a, "branch a"), (&b, "branch b"), (&c, "branch c")];

        let (deleted, failures) = AbortCmd::delete_branches(&ctx, &branches_to_delete).unwrap();

        // `a` deletes cleanly, `b` is rejected, `c` doesn't exist so it's skipped.
        assert_eq!(deleted, 1);
        assert_eq!(failures.len(), 1);
        assert!(failures[0].0.contains("release/b"));
    }

    #[test]
    fn test_attempt_delete_reports_protected_local_branch() {
        let git = FakeGitOps::new()
            .with_current_branch("main")
            .with_branches(vec!["release/my-crate@1.0.0"])
            .with_protected_local_branches(vec!["release/my-crate@1.0.0"]);
        let ctx = test_context(git);

        let errors = AbortCmd::attempt_delete(&ctx, "release/my-crate@1.0.0", true, false);

        assert_eq!(errors.len(), 1);
        assert!(errors[0].starts_with("local:"));
    }

    #[test]
    fn test_attempt_delete_reports_protected_remote_branch() {
        let git = FakeGitOps::new()
            .with_current_branch("main")
            .with_remote_branches(vec!["release/my-crate@1.0.0"])
            .with_protected_remote_branches(vec!["release/my-crate@1.0.0"]);
        let ctx = test_context(git);

        let errors = AbortCmd::attempt_delete(&ctx, "release/my-crate@1.0.0", false, true);

        assert_eq!(errors.len(), 1);
        assert!(errors[0].starts_with("remote:"));
    }

    #[test]
    fn test_abort_non_interactive_reports_protected_remote_branch_instead_of_succeeding() {
        let git = FakeGitOps::new()
            .with_current_branch("main")
            .with_remote_branches(vec!["release/my-crate@1.0.0"])
            .with_protected_remote_branches(vec!["release/my-crate@1.0.0"]);
        let git_ref = git.clone();
        let ctx = test_context(git);

        let cmd = AbortCmd {
            branch: Some("release/my-crate@1.0.0".to_string()),
            dry_run: false,
        };

        let result = cmd.run_non_interactive(&ctx);
        assert!(result.is_ok());
        // The branch protection rejected the delete, so it must still be there.
        assert!(
            git_ref
                .remote_branches("release/*")
                .unwrap()
                .contains(&"release/my-crate@1.0.0".to_string())
        );
    }

    #[test]
    fn test_abort_switches_off_release_branch() {
        let git = FakeGitOps::new()
            .with_current_branch("release/my-crate@1.0.0")
            .with_branches(vec!["main", "release/my-crate@1.0.0"]);
        let ctx = test_context(git);

        let cmd = AbortCmd {
            branch: Some("release/my-crate@1.0.0".to_string()),
            dry_run: false,
        };

        let result = cmd.run_non_interactive(&ctx);
        assert!(result.is_ok());
    }
}
