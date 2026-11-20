//! Abort an in-progress release
//!
//! Deletes all branches associated with a release (main, RC, and prep).
//! Any open PRs will be automatically closed by GitHub when their branches are deleted.

use crate::cmd::release::branches::{attempt_delete, delete_branches, refuse_long_lived};
use crate::cmd::release::start::ReleaseBranchInfo;
use crate::services::Context;
use crate::support::interactive::{Interactivity, MissingAnswers, YesArg};
use crate::support::release_settings::ReleaseSettings;
use clap::Args;
use miette::{IntoDiagnostic, Result, bail};
use std::collections::HashSet;

/// Abort an in-progress release by deleting all associated branches
#[derive(Args)]
#[command(mut_arg("yes", |arg| arg.help("Delete the branches without asking")))]
pub(crate) struct AbortCmd {
    /// Release branch name (e.g. release/jolly-farmer)
    pub branch: Option<String>,

    /// Dry-run mode: show what would be deleted without making changes
    #[arg(long)]
    pub dry_run: bool,

    #[command(flatten)]
    pub yes: YesArg,
}

impl AbortCmd {
    pub(crate) fn run(&self, ctx: &Context) -> Result<()> {
        let interactivity = Interactivity::detect(ctx, self.yes.yes);
        if interactivity.can_prompt() {
            self.run_interactive(ctx)
        } else {
            self.run_non_interactive(ctx, interactivity)
        }
    }

    fn run_interactive(&self, ctx: &Context) -> Result<()> {
        use cliclack::{intro, log, outro, spinner};

        let branch = match &self.branch {
            Some(b) => b.clone(),
            None => match self.select_release_branch(ctx)? {
                Some(b) => b,
                None => {
                    bail!("No branch specified. Usage: release abort <BRANCH>");
                }
            },
        };

        let settings = ReleaseSettings::load(ctx.workspace_root(), &*ctx.fs)?;
        refuse_long_lived(&branch, &settings)?;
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
            let trunk = settings.branches.trunk;
            let default_branch = if ctx.git.branch_exists(&trunk)? {
                trunk
            } else {
                bail!(
                    "Currently on release branch '{}'. Please checkout a different branch first.",
                    current
                );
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
                eprintln!("   {} ({}) - not found", branch, description);
            } else {
                let location = match (local_exists, remote_exists) {
                    (true, true) => "local + remote",
                    (true, false) => "local only",
                    (false, true) => "remote only",
                    _ => "",
                };
                eprintln!("   {} ({}) - {}", branch, description, location);
            }
        }
        eprintln!();

        if self.dry_run {
            outro("Dry run complete - no branches were deleted").into_diagnostic()?;
            return Ok(());
        }

        // Confirm deletion
        let proceed = Interactivity::Prompt.confirm("Delete these branches?", false)?;

        if !proceed {
            bail!("Abort cancelled. Nothing was deleted.");
        }

        // Delete branches
        let sp = spinner();
        sp.start("Deleting branches...");

        let (deleted, failures) = delete_branches(ctx, &branches_to_delete)?;

        sp.stop(format!("Deleted {} branches", deleted));

        for (branch, reason) in &failures {
            log::warning(format!("Failed to delete {}: {}", branch, reason)).into_diagnostic()?;
        }

        if !failures.is_empty() {
            bail!(
                "Release partially aborted: {} branch(es) could not be deleted (see warnings above).",
                failures.len()
            );
        }
        outro("Release aborted. Any open PRs have been automatically closed by GitHub.")
            .into_diagnostic()?;
        Ok(())
    }

    /// Abort without asking: `--yes` stands in for the confirmation.
    fn run_non_interactive(&self, ctx: &Context, interactivity: Interactivity) -> Result<()> {
        let settings = ReleaseSettings::load(ctx.workspace_root(), &*ctx.fs)?;
        // Refuse a long-lived line before asking for --yes, which couldn't help.
        if let Some(branch) = &self.branch {
            refuse_long_lived(branch, &settings)?;
        }

        let mut missing = Vec::new();
        if self.branch.is_none() {
            missing.push("<BRANCH>");
        }
        if !self.dry_run && interactivity == Interactivity::FlagsOnly {
            missing.push("--yes");
        }
        MissingAnswers::check(&missing)?;
        let branch = self.branch.as_ref().expect("checked above");

        let info = ReleaseBranchInfo::parse(branch)
            .ok_or_else(|| miette::miette!("Invalid release branch name: {}", branch))?;

        eprintln!("Aborting release: {}", info.branch_name);

        let rc_branch = info.rc_branch_name();
        let prep_branch = info.prep_branch_name();

        // Check current branch
        let current = ctx.git.current_branch()?;
        if current == info.branch_name || current == rc_branch || current == prep_branch {
            let trunk = settings.branches.trunk;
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

        let mut failed = 0;
        for (branch, description) in &branches_to_delete {
            let local_exists = ctx.git.branch_exists(branch)?;
            let remote_exists = ctx.git.remote_branch_exists(branch)?;

            if !local_exists && !remote_exists {
                eprintln!("  {} ({}) - not found", branch, description);
                continue;
            }

            if self.dry_run {
                eprintln!("[dry-run] Would delete {} ({})", branch, description);
            } else {
                eprint!("  {} ({})... ", branch, description);

                let errors = attempt_delete(ctx, branch, local_exists, remote_exists);
                if errors.is_empty() {
                    eprintln!("deleted");
                } else {
                    eprintln!("failed ({})", errors.join("; "));
                    failed += 1;
                }
            }
        }

        if failed > 0 {
            bail!("Release partially aborted: {failed} branch(es) could not be deleted.");
        }
        if !self.dry_run {
            eprintln!();
            eprintln!("Release aborted!");
        }

        Ok(())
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
    use crate::support::refusal::Refusal;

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
            yes: YesArg { yes: true },
        };

        let result = cmd.run_non_interactive(&ctx, Interactivity::AcceptDefaults);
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
            yes: YesArg::default(),
        };

        let result = cmd.run_non_interactive(&ctx, Interactivity::FlagsOnly);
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
            yes: YesArg::default(),
        };

        let result = cmd.run_non_interactive(&ctx, Interactivity::FlagsOnly);
        assert!(result.is_ok());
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
            yes: YesArg { yes: true },
        };

        let error = cmd
            .run_non_interactive(&ctx, Interactivity::AcceptDefaults)
            .unwrap_err();
        assert_eq!(
            error.to_string(),
            "Release partially aborted: 1 branch(es) could not be deleted."
        );
        // The branch protection rejected the delete, so it must still be there.
        assert!(
            git_ref
                .remote_branches("release/*")
                .unwrap()
                .contains(&"release/my-crate@1.0.0".to_string())
        );
    }

    #[test]
    fn test_abort_refuses_a_long_lived_line() {
        let git = FakeGitOps::new().with_remote_branches(vec!["lts/1.x"]);
        let git_ref = git.clone();
        let ctx = test_context(git);

        let cmd = AbortCmd {
            branch: Some("lts/1.x".to_string()),
            dry_run: false,
            yes: YesArg::default(),
        };

        let error = cmd
            .run_non_interactive(&ctx, Interactivity::FlagsOnly)
            .unwrap_err();
        let refusal = error.downcast_ref::<Refusal>().expect("a refusal");
        assert_eq!(refusal.code(), "long_lived_branch");
        assert!(git_ref.remote_branch_exists("lts/1.x").unwrap());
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
            yes: YesArg { yes: true },
        };

        let result = cmd.run_non_interactive(&ctx, Interactivity::AcceptDefaults);
        assert!(result.is_ok());
    }

    #[test]
    fn without_a_terminal_abort_needs_yes_and_a_branch() {
        let git = FakeGitOps::new()
            .with_current_branch("main")
            .with_remote_branches(vec!["release/jolly-farmer"]);
        let git_ref = git.clone();
        let ctx = test_context(git);

        let cmd = AbortCmd {
            branch: None,
            dry_run: false,
            yes: YesArg::default(),
        };

        let error = cmd
            .run_non_interactive(&ctx, Interactivity::FlagsOnly)
            .unwrap_err();
        assert_eq!(error.to_string(), "Can't ask here, so pass <BRANCH>, --yes");
        assert_eq!(
            git_ref.remote_branches("release/*").unwrap(),
            ["release/jolly-farmer"]
        );
    }
}
