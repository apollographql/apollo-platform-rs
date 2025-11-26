//! Create an RC release
//!
//! This command triggers the release-rc workflow which creates the RC branch,
//! runs CI, and then tags the release if CI passes.

use crate::cmd::release::start::ReleaseBranchInfo;
use crate::core::{git, github};
use clap::Args;
use colored::Colorize;
use miette::{bail, IntoDiagnostic, Result};
use std::collections::HashSet;
use std::io::IsTerminal;
use std::path::Path;
use std::process::Command;

/// Create an RC release for testing
///
/// This triggers the release-rc workflow which:
/// 1. Creates the RC branch with version updates
/// 2. Runs CI on the RC branch
/// 3. If CI passes, creates and pushes RC tags
#[derive(Args)]
pub struct RcCmd {
    /// Release branch name (e.g., release/apollo-errors-v0.2.0)
    pub branch: Option<String>,

    /// Dry-run mode: show what would happen without triggering the workflow
    #[arg(long)]
    pub dry_run: bool,
}

impl RcCmd {
    pub fn run(&self, workspace_root: &Path) -> Result<()> {
        let branch = match &self.branch {
            Some(b) => b.clone(),
            None => match select_release_for_rc(workspace_root)? {
                Some(b) => b,
                None => bail!("No branch specified. Usage: release rc <BRANCH>"),
            },
        };

        // Normalize branch name - strip -rc suffix if present
        let base_branch = branch.strip_suffix("-rc").unwrap_or(&branch).to_string();

        let info = ReleaseBranchInfo::parse(&base_branch)
            .ok_or_else(|| miette::miette!("Invalid release branch name: {}", base_branch))?;

        if self.dry_run {
            println!(
                "{}",
                "[dry-run] Preview mode - workflow will not be triggered".yellow()
            );
            println!();
        }

        // Verify release branch exists
        git::fetch_origin(workspace_root)?;
        if !git::remote_branch_exists(workspace_root, &info.branch_name)? {
            bail!(
                "Release branch '{}' does not exist on origin.\n\
                 Run `release start` first to create it.",
                info.branch_name
            );
        }

        let rc_number = info.next_rc_number(workspace_root)?;

        println!("Creating RC.{} for: {}", rc_number, info.branch_name.cyan());
        println!();

        if self.dry_run {
            println!(
                "{} Would trigger release-rc workflow for {}",
                "[dry-run]".yellow(),
                info.branch_name.cyan()
            );
            return Ok(());
        }

        println!("Triggering release-rc workflow...");
        trigger_rc_workflow(workspace_root, &info.branch_name)?;

        println!();
        println!("{}", "RC workflow triggered!".green().bold());
        println!();
        println!("The workflow will:");
        println!("  1. Create RC branch with -rc.{} versions", rc_number);
        println!("  2. Run CI on the RC branch");
        println!("  3. If CI passes, create and push RC tags");
        println!();
        let actions_url = github::get_actions_url(workspace_root);
        println!("Monitor progress at: {}", actions_url.cyan());

        Ok(())
    }
}

/// Trigger the release-rc workflow
fn trigger_rc_workflow(workspace_root: &Path, branch: &str) -> Result<()> {
    let output = Command::new("gh")
        .args([
            "workflow",
            "run",
            "release-rc.yml",
            "-f",
            &format!("branch={}", branch),
        ])
        .current_dir(workspace_root)
        .output()
        .into_diagnostic()?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        bail!("Failed to trigger workflow: {}", stderr);
    }

    Ok(())
}

/// Select a release branch for RC creation with status info
fn select_release_for_rc(workspace_root: &Path) -> Result<Option<String>> {
    if !std::io::stdin().is_terminal() {
        return Ok(None);
    }

    // Fetch latest remote refs
    let _ = Command::new("git")
        .args(["fetch", "--prune", "--tags"])
        .current_dir(workspace_root)
        .output();

    // Collect release branches from both local and remote
    let local_branches = git::list_branches(workspace_root, "release/*")?;
    let remote_branches = git::list_remote_branches(workspace_root, "release/*")?;

    // Combine and dedupe, filtering out -rc and -final branches
    let mut branches: HashSet<String> = HashSet::new();
    for branch in local_branches.into_iter().chain(remote_branches) {
        if !branch.ends_with("-rc") && !branch.ends_with("-final") {
            branches.insert(branch);
        }
    }

    if branches.is_empty() {
        bail!("No release branches found. Create one with: release start <CRATE>");
    }

    // Get RC count for each release
    let mut release_info: Vec<(String, u32)> = Vec::new();

    for branch in &branches {
        if let Some(info) = ReleaseBranchInfo::parse(branch) {
            // next_rc_number returns the NEXT number, so current count is N-1
            let next_rc = info.next_rc_number(workspace_root).unwrap_or(1);
            let existing_rc_count = next_rc.saturating_sub(1);
            release_info.push((branch.clone(), existing_rc_count));
        }
    }

    // Sort by branch name
    release_info.sort_by(|a, b| a.0.cmp(&b.0));

    // Build display items with RC count
    let items: Vec<String> = release_info
        .iter()
        .map(|(branch, rc_count)| {
            if *rc_count > 0 {
                format!("{} (rc.{} exists)", branch, rc_count)
            } else {
                format!("{} (no RC yet)", branch)
            }
        })
        .collect();

    let selection = dialoguer::FuzzySelect::new()
        .with_prompt("Select a release to create RC")
        .items(&items)
        .default(0)
        .interact_opt()
        .map_err(|e| miette::miette!("Selection cancelled: {}", e))?;

    match selection {
        Some(idx) => Ok(Some(release_info[idx].0.clone())),
        None => Ok(None),
    }
}
