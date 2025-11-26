//! Finish a release
//!
//! Triggers the release-publish workflow after the final PR has been merged.

use crate::cmd::release::start::ReleaseBranchInfo;
use crate::core::git;
use clap::Args;
use colored::Colorize;
use miette::{bail, IntoDiagnostic, Result};
use serde::Deserialize;
use std::collections::HashSet;
use std::io::IsTerminal;
use std::path::Path;
use std::process::Command;

/// Finish a release by triggering the publish workflow
#[derive(Args)]
pub struct FinishCmd {
    /// Release branch name (e.g., release/apollo-errors-v0.2.0)
    pub branch: Option<String>,

    /// Dry-run mode: show what would happen without triggering the workflow
    #[arg(long)]
    pub dry_run: bool,
}

/// PR state information from GitHub
#[derive(Debug, Deserialize)]
struct PrState {
    state: String,
    #[serde(rename = "mergedAt")]
    merged_at: Option<String>,
    number: u32,
}

impl FinishCmd {
    pub fn run(&self, workspace_root: &Path) -> Result<()> {
        let branch = match &self.branch {
            Some(b) => b.clone(),
            None => match select_finishable_release(workspace_root)? {
                Some(b) => b,
                None => bail!("No branch specified. Usage: release finish <BRANCH>"),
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

        println!("Finishing release: {}", info.branch_name.cyan());
        println!();

        // Check if the final PR exists and is merged
        let final_branch = info.final_branch_name();
        let pr_state = get_pr_for_branch(workspace_root, &final_branch)?;

        match pr_state {
            Some(pr) => {
                if pr.merged_at.is_some() {
                    println!("{} Final PR #{} has been merged", "✓".green(), pr.number);
                    println!();

                    if self.dry_run {
                        println!(
                            "{} Would trigger release-publish workflow for {}",
                            "[dry-run]".yellow(),
                            info.branch_name.cyan()
                        );
                    } else {
                        println!("Triggering release-publish workflow...");
                        trigger_publish_workflow(workspace_root, &info.branch_name)?;
                        println!();
                        println!("{}", "Release publish workflow triggered!".green().bold());
                        println!();
                        println!("Next steps:");
                        println!(
                            "  1. Monitor the workflow at: {}",
                            "https://github.com/<owner>/<repo>/actions".dimmed()
                        );
                        println!("  2. After completion, merge the reconciliation PR");
                    }
                } else {
                    println!(
                        "{} Final PR #{} is {} (not merged yet)",
                        "!".yellow(),
                        pr.number,
                        pr.state.yellow()
                    );
                    println!();
                    println!("The final PR must be merged before finishing the release.");
                    println!(
                        "Please merge PR #{} first, then run this command again.",
                        pr.number
                    );
                }
            }
            None => {
                bail!(
                    "No PR found for final branch '{}'. \
                     The release may not have been properly started.",
                    final_branch
                );
            }
        }

        Ok(())
    }
}

/// Get the PR associated with a branch (as head ref)
fn get_pr_for_branch(workspace_root: &Path, branch: &str) -> Result<Option<PrState>> {
    let output = Command::new("gh")
        .args([
            "pr",
            "list",
            "--head",
            branch,
            "--state",
            "all",
            "--json",
            "state,mergedAt,number",
            "--limit",
            "1",
        ])
        .current_dir(workspace_root)
        .output()
        .into_diagnostic()?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        bail!("Failed to get PR info: {}", stderr);
    }

    let prs: Vec<PrState> = serde_json::from_slice(&output.stdout).into_diagnostic()?;
    Ok(prs.into_iter().next())
}

/// Trigger the release-publish workflow
fn trigger_publish_workflow(workspace_root: &Path, branch: &str) -> Result<()> {
    let output = Command::new("gh")
        .args([
            "workflow",
            "run",
            "release-publish.yml",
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

/// Select a release branch that is ready to finish (has merged final PR)
fn select_finishable_release(workspace_root: &Path) -> Result<Option<String>> {
    if !std::io::stdin().is_terminal() {
        return Ok(None);
    }

    // Fetch latest remote refs
    let _ = Command::new("git")
        .args(["fetch", "--prune"])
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

    // Check status of each release
    let mut release_statuses: Vec<(String, bool, Option<u32>)> = Vec::new();

    println!("Checking release status...");
    println!();

    for branch in &branches {
        if let Some(info) = ReleaseBranchInfo::parse(branch) {
            let final_branch = info.final_branch_name();
            let pr_state = get_pr_for_branch(workspace_root, &final_branch)?;

            let (is_merged, pr_num) = match &pr_state {
                Some(pr) => (pr.merged_at.is_some(), Some(pr.number)),
                None => (false, None),
            };

            release_statuses.push((branch.clone(), is_merged, pr_num));
        }
    }

    // Sort: merged first, then by branch name
    release_statuses.sort_by(|a, b| match (a.1, b.1) {
        (true, false) => std::cmp::Ordering::Less,
        (false, true) => std::cmp::Ordering::Greater,
        _ => a.0.cmp(&b.0),
    });

    // Build display items
    let items: Vec<String> = release_statuses
        .iter()
        .map(|(branch, is_merged, pr_num)| {
            let status = if *is_merged {
                format!("{} merged", "✓".green())
            } else if pr_num.is_some() {
                format!("{} PR open", "○".yellow())
            } else {
                format!("{} no PR", "?".dimmed())
            };

            let pr_info = pr_num.map(|n| format!(" (PR #{})", n)).unwrap_or_default();

            format!("{}{} - {}", branch, pr_info, status)
        })
        .collect();

    let selection = dialoguer::FuzzySelect::new()
        .with_prompt("Select a release to finish")
        .items(&items)
        .default(0)
        .interact_opt()
        .map_err(|e| miette::miette!("Selection cancelled: {}", e))?;

    match selection {
        Some(idx) => Ok(Some(release_statuses[idx].0.clone())),
        None => Ok(None),
    }
}
