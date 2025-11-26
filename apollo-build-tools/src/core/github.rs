//! GitHub API utilities via `gh` CLI
//!
//! Shared functionality for interacting with GitHub PRs.

use miette::{bail, IntoDiagnostic, Result};
use serde::Deserialize;
use std::path::Path;
use std::process::Command;

/// Information about a Pull Request
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct PrInfo {
    pub(crate) number: u32,
    pub(crate) title: String,
    #[serde(rename = "baseRefName")]
    pub(crate) base_ref_name: String,
    #[serde(default)]
    pub(crate) body: String,
}

impl PrInfo {
    /// Get the base ref with origin prefix for git operations
    pub(crate) fn base_ref(&self) -> String {
        format!("origin/{}", self.base_ref_name)
    }
}

/// Get the GitHub Actions URL for the current repository
pub(crate) fn get_actions_url(workspace_root: &Path) -> String {
    // Try to get repo URL from gh CLI
    let output = Command::new("gh")
        .args(["repo", "view", "--json", "url", "-q", ".url"])
        .current_dir(workspace_root)
        .output();

    if let Ok(output) = output {
        if output.status.success() {
            let url = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !url.is_empty() {
                return format!("{}/actions", url);
            }
        }
    }

    // Fallback to placeholder
    "https://github.com/<owner>/<repo>/actions".to_string()
}

/// Fetch PR information from GitHub
///
/// If `pr_number` is None, fetches the PR for the current branch.
pub(crate) fn get_pr_info(workspace_root: &Path, pr_number: Option<u32>) -> Result<PrInfo> {
    let mut args = vec!["pr", "view", "--json", "number,title,baseRefName,body,url"];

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
            body: String::new(),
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
