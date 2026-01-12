//! Abort an in-progress release
//!
//! Deletes all branches associated with a release (main, RC, and final).
//! Any open PRs will be automatically closed by GitHub when their branches are deleted.

use crate::cmd::release::start::ReleaseBranchInfo;
use crate::core::interactive;
use crate::core::services::Context;
use clap::Args;
use colored::Colorize;
use miette::{Result, bail};

/// Abort an in-progress release by deleting all associated branches
#[derive(Args)]
pub struct AbortCmd {
    /// Release branch name (e.g., release/apollo-errors@0.2.0)
    pub branch: Option<String>,

    /// Dry-run mode: show what would be deleted without making changes
    #[arg(long)]
    pub dry_run: bool,
}

impl AbortCmd {
    pub fn run(&self, ctx: &Context) -> Result<()> {
        let branch = match &self.branch {
            Some(b) => b.clone(),
            None => match interactive::select_release_branch(ctx)? {
                Some(b) => b,
                None => bail!("No branch specified. Usage: release abort <BRANCH>"),
            },
        };

        let info = ReleaseBranchInfo::parse(&branch)
            .ok_or_else(|| miette::miette!("Invalid release branch name: {}", branch))?;

        if self.dry_run {
            println!(
                "{}",
                "[dry-run] Preview mode - no changes will be made".yellow()
            );
            println!();
        }

        println!("Aborting release: {}", info.branch_name.cyan());
        println!();

        let rc_branch = info.rc_branch_name();
        let final_branch = info.final_branch_name();

        // Collect branches to delete
        let branches_to_delete = vec![
            (&info.branch_name, "main release branch"),
            (&rc_branch, "RC branch"),
            (&final_branch, "final branch"),
        ];

        // Check current branch - we can't delete the branch we're on
        let current = ctx.git.current_branch()?;
        if current == info.branch_name || current == rc_branch || current == final_branch {
            // Switch to main or master first
            let default_branch = if ctx.git.branch_exists("main")? {
                "main"
            } else if ctx.git.branch_exists("master")? {
                "master"
            } else {
                bail!(
                    "Currently on release branch '{}'. Please checkout a different branch first.",
                    current
                );
            };

            if !self.dry_run {
                println!("Switching to {} branch first...", default_branch);
                ctx.git.checkout(default_branch)?;
            }
        }

        println!("{}", "Deleting branches:".bold());

        for (branch, description) in &branches_to_delete {
            let local_exists = ctx.git.branch_exists(branch)?;
            let remote_exists = ctx.git.remote_branch_exists(branch)?;

            if !local_exists && !remote_exists {
                println!(
                    "  {} ({}) - {}",
                    branch.dimmed(),
                    description,
                    "not found".dimmed()
                );
                continue;
            }

            if self.dry_run {
                println!(
                    "  {} Would delete {} ({})",
                    "[dry-run]".yellow(),
                    branch.cyan(),
                    description
                );
            } else {
                print!("  {} ({})... ", branch.cyan(), description);

                // Delete local branch if it exists
                if local_exists && let Err(e) = ctx.git.delete_branch(branch) {
                    println!("{}", format!("local delete failed: {}", e).red());
                }

                // Delete remote branch if it exists
                if remote_exists {
                    if let Err(e) = ctx.git.delete_remote_branch(branch, false) {
                        println!("{}", format!("remote delete failed: {}", e).red());
                    } else {
                        println!("{}", "deleted".green());
                    }
                } else if local_exists {
                    println!("{}", "deleted (local only)".green());
                }
            }
        }

        println!();
        if self.dry_run {
            println!(
                "{}",
                "No changes made. Run without --dry-run to delete branches.".yellow()
            );
        } else {
            println!("{}", "Release aborted successfully!".green().bold());
            println!();
            println!("Any open PRs for these branches have been automatically closed by GitHub.");
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::services::fake::{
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

        let result = cmd.run(&ctx);
        assert!(result.is_err());
        assert!(result
            .unwrap_err()
            .to_string()
            .contains("Invalid release branch"));
    }

    #[test]
    fn test_abort_dry_run_no_branches_exist() {
        let git = FakeGitOps::new().with_current_branch("main");
        let ctx = test_context(git);

        let cmd = AbortCmd {
            branch: Some("release/my-crate@1.0.0".to_string()),
            dry_run: true,
        };

        // Should succeed in dry-run mode even if branches don't exist
        let result = cmd.run(&ctx);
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

        // Should succeed in dry-run mode
        let result = cmd.run(&ctx);
        assert!(result.is_ok());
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

        // Should switch to main and then delete the release branch
        let result = cmd.run(&ctx);
        assert!(result.is_ok());
    }

    #[test]
    fn test_abort_cmd_parses_branch() {
        let cmd = AbortCmd {
            branch: Some("release/apollo-errors@0.2.0".to_string()),
            dry_run: false,
        };

        let info = ReleaseBranchInfo::parse(cmd.branch.as_ref().unwrap()).unwrap();
        assert_eq!(info.primary_crate, "apollo-errors");
    }

    #[test]
    fn test_abort_cmd_branch_names() {
        let info = ReleaseBranchInfo::parse("release/apollo-errors@0.2.0").unwrap();

        // Verify all branch names that would be deleted
        assert_eq!(info.branch_name, "release/apollo-errors@0.2.0");
        assert_eq!(info.rc_branch_name(), "release/apollo-errors@0.2.0-rc");
        assert_eq!(info.final_branch_name(), "release/apollo-errors@0.2.0-final");
    }
}
