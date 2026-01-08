//! GitHub API utilities via `gh` CLI
//!
//! Shared functionality for interacting with GitHub PRs.
//! Functions delegate to the `GithubOps` trait implementation for testability.

use super::services::{GithubOps, RealGithubOps};
use miette::{IntoDiagnostic, Result};
use serde::Deserialize;
use std::path::Path;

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

/// Create a real github operations instance for the given workspace
fn github_ops(workspace_root: &Path) -> RealGithubOps {
    RealGithubOps::new(workspace_root.to_path_buf())
}

/// Get the GitHub Actions URL for the current repository
pub(crate) fn get_actions_url(workspace_root: &Path) -> String {
    if let Ok(Some(url)) = github_ops(workspace_root).repo_url() {
        return format!("{}/actions", url);
    }
    // Fallback to placeholder
    "https://github.com/<owner>/<repo>/actions".to_string()
}

/// Fetch PR information from GitHub
///
/// If `pr_number` is None, fetches the PR for the current branch.
pub(crate) fn get_pr_info(workspace_root: &Path, pr_number: Option<u32>) -> Result<PrInfo> {
    let json = github_ops(workspace_root).pr_view(pr_number)?;
    serde_json::from_str(&json).into_diagnostic()
}

/// Find a PR by head and base branch, returning just the PR number
pub(crate) fn find_pr_by_head_and_base(
    workspace_root: &Path,
    head: &str,
    base: &str,
) -> Result<Option<u32>> {
    let number_str = github_ops(workspace_root).pr_list(base, head)?;
    if number_str.is_empty() {
        return Ok(None);
    }
    Ok(number_str.parse().ok())
}

/// Create a PR and return its URL
pub(crate) fn create_pr(
    workspace_root: &Path,
    title: &str,
    body: &str,
    base: &str,
    head: &str,
) -> Result<String> {
    github_ops(workspace_root).pr_create(base, head, title, body)
}

/// Trigger a GitHub Actions workflow
pub(crate) fn trigger_workflow(
    workspace_root: &Path,
    workflow_file: &str,
    inputs: &[(&str, &str)],
) -> Result<()> {
    github_ops(workspace_root).workflow_run(workflow_file, inputs)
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
