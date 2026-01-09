//! GitHub CLI operations trait

use miette::Result;

/// PR search result for changelog collection
#[derive(Debug, Clone, Default)]
pub struct PrSearchResult {
    pub number: u32,
    pub title: String,
    pub author: String,
}

/// GitHub CLI operations abstraction
///
/// This trait abstracts gh CLI subprocess calls, enabling testing without
/// actual GitHub operations.
pub trait GithubOps {
    /// Get repository URL
    fn repo_url(&self) -> Result<Option<String>>;

    /// Get PR info as JSON
    fn pr_view(&self, pr_number: Option<u32>) -> Result<String>;

    /// List PRs matching base and head, return JSON
    fn pr_list(&self, base: &str, head: &str) -> Result<String>;

    /// Create a PR and return the output (URL)
    fn pr_create(&self, base: &str, head: &str, title: &str, body: &str) -> Result<String>;

    /// Trigger a workflow
    fn workflow_run(&self, workflow: &str, inputs: &[(&str, &str)]) -> Result<()>;

    /// Search for merged PRs containing a commit hash
    fn pr_search_by_commit(&self, commit_hash: &str) -> Result<Option<PrSearchResult>>;

    /// Get PR author by PR number
    fn pr_author(&self, pr_number: u32) -> Result<Option<String>>;

    /// Search for GitHub username by email
    fn user_search_by_email(&self, email: &str) -> Result<Option<String>>;
}
