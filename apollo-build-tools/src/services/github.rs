//! GitHub CLI operations trait

use miette::Result;
use serde::Deserialize;

/// Information about a Pull Request
#[derive(Debug, Clone, Deserialize, Default)]
pub(crate) struct PrInfo {
    pub number: u32,
    pub title: String,
    #[serde(rename = "baseRefName", default)]
    pub base_ref_name: String,
    #[serde(default)]
    pub body: String,
}

impl PrInfo {
    /// Get the base ref with origin prefix for git operations
    pub(crate) fn base_ref(&self) -> String {
        format!("origin/{}", self.base_ref_name)
    }
}

/// PR search result for changelog collection
#[derive(Debug, Clone, Default)]
pub(crate) struct PrSearchResult {
    pub number: u32,
    pub title: String,
    pub author: String,
}

/// PR state information
#[derive(Debug, Clone, Default)]
pub(crate) struct PrState {
    pub number: u32,
    pub state: String,
    pub merged_at: Option<String>,
}

/// GitHub CLI operations abstraction
///
/// This trait abstracts gh CLI subprocess calls, enabling testing without
/// actual GitHub operations.
pub(crate) trait GithubOps {
    /// Get repository URL
    fn repo_url(&self) -> Result<Option<String>>;

    /// Get PR info for current branch or specific PR number
    fn pr_view(&self, pr_number: Option<u32>) -> Result<PrInfo>;

    /// Find PR number matching base and head branches
    fn pr_list(&self, base: &str, head: &str) -> Result<Option<u32>>;

    /// List PRs by head branch with state filter, returns first match
    fn pr_list_by_head(&self, head: &str, state: &str) -> Result<Option<PrState>>;

    /// Create a PR and return the output (URL)
    fn pr_create(&self, base: &str, head: &str, title: &str, body: &str) -> Result<String>;

    /// Create a PR with draft option
    fn pr_create_with_options(
        &self,
        base: &str,
        title: &str,
        body: &str,
        draft: bool,
    ) -> Result<String>;

    /// Edit a PR title
    fn pr_edit_title(&self, pr_number: u32, title: &str) -> Result<()>;

    /// Edit a PR body
    fn pr_edit_body(&self, pr_number: u32, body: &str) -> Result<()>;

    /// Trigger a workflow
    fn workflow_run(&self, workflow: &str, inputs: &[(&str, &str)]) -> Result<()>;

    /// Search for merged PRs containing a commit hash
    fn pr_search_by_commit(&self, commit_hash: &str) -> Result<Option<PrSearchResult>>;

    /// Get PR author by PR number
    fn pr_author(&self, pr_number: u32) -> Result<Option<String>>;

    /// Search for GitHub username by email
    fn user_search_by_email(&self, email: &str) -> Result<Option<String>>;

    /// Create a GitHub release for a tag
    fn release_create(&self, tag: &str, title: &str, notes: &str) -> Result<()>;
}
