//! Create reconciliation PR to merge release branch into main
//!
//! After a release is published, this command creates a PR to merge
//! the release branch back into main, bringing version bumps and
//! changelog updates.

use crate::cmd::release::start::ReleaseBranchInfo;
use crate::core::{cargo, git, github};
use clap::Args;
use colored::Colorize;
use miette::{Result, bail};
use std::path::Path;

/// Create reconciliation PR to merge release branch into main (CI only)
///
/// After tags are pushed and GitHub releases created, this command
/// creates a PR to merge the release branch back into main.
#[derive(Args)]
pub struct ReconcileCmd {
    /// Release branch name (e.g., release/apollo-errors@0.2.0)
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

        // Ensure we're on the release branch and it's clean
        git::checkout_branch(workspace_root, &info.branch_name)?;
        if git::has_uncommitted_changes(workspace_root)? {
            bail!("Working directory has uncommitted changes. Commit or stash them first.");
        }

        // Update Cargo.lock now that tags are pushed and stable.
        // This ensures the lockfile has valid git SHAs that won't change.
        println!("{}", "Updating Cargo.lock:".bold());
        cargo::update_lockfile(workspace_root)?;

        // Commit and push. If lockfile changed, commit it. Otherwise create an
        // empty commit to ensure CI runs on the PR.
        if git::has_uncommitted_changes(workspace_root)? {
            git::add_all(workspace_root)?;
            git::commit(workspace_root, "chore: update Cargo.lock after release")?;
        } else {
            git::commit_empty(workspace_root, "chore: trigger CI for reconciliation")?;
        }
        git::push_branch(workspace_root, false)?;
        println!();

        // Create the PR
        // Use chore(reconcile) prefix so PR checks skip validation
        let title = format!(
            "chore(reconcile): {} v{} release",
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

        // Extract PR number from URL and enable auto-merge
        // URL format: https://github.com/owner/repo/pull/123
        if let Some(pr_number) = pr_url
            .split('/')
            .next_back()
            .and_then(|s| s.parse::<u32>().ok())
        {
            println!();
            println!("Enabling auto-merge...");
            match github::enable_auto_merge(workspace_root, pr_number) {
                Ok(()) => {
                    println!(
                        "{} Auto-merge enabled - PR will merge when checks pass",
                        "✓".green()
                    );
                }
                Err(e) => {
                    // Don't fail the whole command if auto-merge fails
                    // (repo might not have auto-merge enabled)
                    println!("{} Could not enable auto-merge: {}", "⚠".yellow(), e);
                }
            }
        }

        Ok(())
    }
}
