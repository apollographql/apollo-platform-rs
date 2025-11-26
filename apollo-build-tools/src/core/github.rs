//! GitHub API utilities via `gh` CLI
//!
//! Shared functionality for interacting with GitHub PRs.

use colored::Colorize;
use miette::{bail, IntoDiagnostic, Result};
use serde::Deserialize;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

/// Information about a Pull Request
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct PrInfo {
    pub(crate) number: u32,
    pub(crate) title: String,
    #[serde(rename = "baseRefName")]
    pub(crate) base_ref_name: String,
}

impl PrInfo {
    /// Get the base ref with origin prefix for git operations
    pub(crate) fn base_ref(&self) -> String {
        format!("origin/{}", self.base_ref_name)
    }
}

/// Options for creating a pull request
pub(crate) struct CreatePrOptions<'a> {
    pub(crate) base: &'a str,
    pub(crate) title: &'a str,
    pub(crate) body: &'a str,
    pub(crate) draft: bool,
}

/// Counter for generating fake PR numbers in dry-run mode
static DRY_RUN_PR_COUNTER: AtomicU64 = AtomicU64::new(9000);

/// Create a pull request and return its URL
pub(crate) fn create_pr(
    workspace_root: &Path,
    options: &CreatePrOptions,
    dry_run: bool,
) -> Result<String> {
    if dry_run {
        let fake_pr = DRY_RUN_PR_COUNTER.fetch_add(1, Ordering::SeqCst);
        let draft_indicator = if options.draft { " (draft)" } else { "" };
        println!();
        println!(
            "{} Would create PR #{}{}:",
            "[dry-run]".yellow(),
            fake_pr,
            draft_indicator
        );
        println!("  Base: {}", options.base.cyan());
        println!("  Title: {}", options.title);
        // Show first line of body only
        if let Some(first_line) = options.body.lines().next() {
            println!("  Body: {}...", first_line);
        }
        return Ok(format!("https://github.com/example/repo/pull/{}", fake_pr));
    }

    let mut args = vec![
        "pr",
        "create",
        "--base",
        options.base,
        "--title",
        options.title,
        "--body",
        options.body,
    ];

    if options.draft {
        args.push("--draft");
    }

    let output = Command::new("gh")
        .args(&args)
        .current_dir(workspace_root)
        .output()
        .into_diagnostic()?;

    if !output.status.success() {
        bail!(
            "Failed to create PR: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    let url = String::from_utf8_lossy(&output.stdout).trim().to_string();
    Ok(url)
}

/// Fetch PR information from GitHub
///
/// If `pr_number` is None, fetches the PR for the current branch.
pub(crate) fn get_pr_info(workspace_root: &Path, pr_number: Option<u32>) -> Result<PrInfo> {
    let mut args = vec![
        "pr",
        "view",
        "--json",
        "number,title,baseRefName,body,url",
    ];

    let pr_arg = pr_number.map(|n| n.to_string());
    if let Some(ref n) = pr_arg {
        args.push(n);
    }

    let output = Command::new("gh")
        .args(&args)
        .current_dir(workspace_root)
        .output()
        .into_diagnostic()?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        if stderr.contains("no pull requests found") || stderr.contains("Could not resolve") {
            bail!("No PR found for current branch. Create a PR first.");
        }
        bail!("Failed to get PR info: {}", stderr);
    }

    serde_json::from_slice(&output.stdout).into_diagnostic()
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pr_info_base_ref() {
        let pr = PrInfo {
            number: 123,
            title: "feat: test".to_string(),
            base_ref_name: "main".to_string(),
        };
        assert_eq!(pr.base_ref(), "origin/main");
    }

    #[test]
    fn test_pr_info_deserialize() {
        let json = r#"{
            "number": 42,
            "title": "fix: something",
            "baseRefName": "develop"
        }"#;

        let pr: PrInfo = serde_json::from_str(json).unwrap();
        assert_eq!(pr.number, 42);
        assert_eq!(pr.title, "fix: something");
        assert_eq!(pr.base_ref_name, "develop");
    }
}
