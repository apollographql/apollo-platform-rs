//! Create reconciliation PR to merge release branch into main
//!
//! After a release is published, this command creates a PR to merge
//! the release branch back into main, bringing version bumps and
//! changelog updates.

use crate::cmd::release::start::ReleaseBranchInfo;
use crate::core::{git, github};
use clap::Args;
use colored::Colorize;
use miette::Result;
use std::path::Path;

/// Create reconciliation PR to merge release branch into main (CI only)
///
/// After tags are pushed and GitHub releases created, this command
/// creates a PR to merge the release branch back into main.
#[derive(Args)]
pub struct ReconcileCmd {
    /// Release branch name (e.g., release/apollo-errors-v0.2.0)
    /// If not specified, detects from current git branch.
    pub branch: Option<String>,

    /// Dry-run mode: show what would happen without creating the PR
    #[arg(long)]
    pub dry_run: bool,
}

impl ReconcileCmd {
    pub fn run(&self, workspace_root: &Path) -> Result<()> {
        let branch = match &self.branch {
            Some(b) => b.clone(),
            None => git::current_branch(workspace_root)?,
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
        if let Some(pr_number) =
            github::find_pr_by_head_and_base(workspace_root, &info.branch_name, "main")?
        {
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

        // Create the PR
        let title = format!(
            "chore: reconcile {} v{} release",
            info.primary_crate, info.version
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
            info.version
        );

        let pr_url = github::create_pr(workspace_root, &title, &body, "main", &info.branch_name)?;
        println!();
        println!("{}", "Reconciliation PR created!".green().bold());
        println!("  {}", pr_url.cyan());

        Ok(())
    }
}
