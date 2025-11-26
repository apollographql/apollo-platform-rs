//! Sync tags to a target repository

use clap::Args;
use colored::Colorize;
use miette::{bail, IntoDiagnostic, Result};
use std::path::Path;
use std::process::Command;

#[derive(Args)]
pub struct SyncTagsCmd {
    /// Target repository URL
    #[arg(value_name = "REPO_URL")]
    pub target: String,
}

impl SyncTagsCmd {
    pub fn run(&self, workspace_root: &Path) -> Result<()> {
        println!("Syncing tags to {}", self.target.cyan());

        // Fetch all tags from origin to ensure local state is current
        println!("  Fetching tags from origin...");
        self.fetch_tags(workspace_root)?;

        // Get all local tags
        let tags = self.list_all_tags(workspace_root)?;
        if tags.is_empty() {
            println!("  No tags to sync");
            return Ok(());
        }

        println!("  Found {} tags to sync", tags.len());

        // Push all tags to target with force
        println!("  Pushing tags to target (force)...");
        self.push_all_tags(workspace_root, &self.target)?;

        println!(
            "\n{} Synced {} tags to target repository",
            "✓".green(),
            tags.len()
        );

        Ok(())
    }

    fn fetch_tags(&self, workspace_root: &Path) -> Result<()> {
        let output = Command::new("git")
            .args(["fetch", "origin", "--tags", "--force"])
            .current_dir(workspace_root)
            .output()
            .into_diagnostic()?;

        if !output.status.success() {
            bail!(
                "Failed to fetch tags from origin: {}",
                String::from_utf8_lossy(&output.stderr)
            );
        }

        Ok(())
    }

    fn list_all_tags(&self, workspace_root: &Path) -> Result<Vec<String>> {
        let output = Command::new("git")
            .args(["tag", "-l"])
            .current_dir(workspace_root)
            .output()
            .into_diagnostic()?;

        if !output.status.success() {
            bail!(
                "Failed to list tags: {}",
                String::from_utf8_lossy(&output.stderr)
            );
        }

        let tags = String::from_utf8_lossy(&output.stdout)
            .lines()
            .filter(|l| !l.is_empty())
            .map(String::from)
            .collect();

        Ok(tags)
    }

    fn push_all_tags(&self, workspace_root: &Path, target: &str) -> Result<()> {
        // Add target as a remote if not already present
        let remote_name = "sync-target";

        // Remove remote if it exists (ignore errors)
        let _ = Command::new("git")
            .args(["remote", "remove", remote_name])
            .current_dir(workspace_root)
            .output();

        // Add the remote
        let output = Command::new("git")
            .args(["remote", "add", remote_name, target])
            .current_dir(workspace_root)
            .output()
            .into_diagnostic()?;

        if !output.status.success() {
            bail!(
                "Failed to add remote '{}': {}",
                remote_name,
                String::from_utf8_lossy(&output.stderr)
            );
        }

        // Push all tags with force
        let output = Command::new("git")
            .args(["push", remote_name, "--tags", "--force"])
            .current_dir(workspace_root)
            .output()
            .into_diagnostic()?;

        // Clean up the remote
        let _ = Command::new("git")
            .args(["remote", "remove", remote_name])
            .current_dir(workspace_root)
            .output();

        if !output.status.success() {
            bail!(
                "Failed to push tags to target: {}",
                String::from_utf8_lossy(&output.stderr)
            );
        }

        Ok(())
    }
}
