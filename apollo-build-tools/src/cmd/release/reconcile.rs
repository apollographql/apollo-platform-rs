//! Create reconciliation PR to merge release branch into main
//!
//! After a release is published, this command creates a PR to merge
//! the release branch back into main, bringing version bumps and
//! changelog updates.

use crate::cmd::release::start::ReleaseBranchInfo;
use crate::core::git;
use clap::Args;
use colored::Colorize;
use miette::{bail, IntoDiagnostic, Result};
use std::path::Path;
use std::process::Command;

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
        let existing_pr = self.get_existing_pr(workspace_root, &info.branch_name)?;
        if let Some(pr_number) = existing_pr {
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
        let pr_url = self.create_pr(workspace_root, &info)?;
        println!();
        println!("{}", "Reconciliation PR created!".green().bold());
        println!("  {}", pr_url.cyan());

        Ok(())
    }

    /// Check if a reconciliation PR already exists
    fn get_existing_pr(&self, workspace_root: &Path, branch: &str) -> Result<Option<u32>> {
        let output = Command::new("gh")
            .args([
                "pr",
                "list",
                "--base",
                "main",
                "--head",
                branch,
                "--json",
                "number",
                "--jq",
                ".[0].number",
            ])
            .current_dir(workspace_root)
            .output()
            .into_diagnostic()?;

        if !output.status.success() {
            return Ok(None);
        }

        let number_str = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if number_str.is_empty() {
            return Ok(None);
        }

        Ok(number_str.parse().ok())
    }

    /// Create the reconciliation PR
    fn create_pr(&self, workspace_root: &Path, info: &ReleaseBranchInfo) -> Result<String> {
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

        let output = Command::new("gh")
            .args([
                "pr",
                "create",
                "--base",
                "main",
                "--head",
                &info.branch_name,
                "--title",
                &title,
                "--body",
                &body,
            ])
            .current_dir(workspace_root)
            .output()
            .into_diagnostic()?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            bail!("Failed to create PR: {}", stderr);
        }

        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    }
}
