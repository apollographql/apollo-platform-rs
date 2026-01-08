//! GitHub API utilities via `gh` CLI
//!
//! This module provides the PrInfo type and helper functions for GitHub operations.
//! Commands should use ctx.github for most GitHub operations.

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

/// Fetch PR information from GitHub
///
/// If `pr_number` is None, fetches the PR for the current branch.
pub(crate) fn get_pr_info(workspace_root: &Path, pr_number: Option<u32>) -> Result<PrInfo> {
    let github = RealGithubOps::new(workspace_root.to_path_buf());
    let json = github.pr_view(pr_number)?;
    serde_json::from_str(&json).into_diagnostic()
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
