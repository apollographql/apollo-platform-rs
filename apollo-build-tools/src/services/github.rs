//! GitHub CLI operations trait

use miette::Result;

/// PR search result for changelog collection
#[derive(Debug, Clone, Default)]
pub struct PrSearchResult {
    pub number: u32,
    pub title: String,
    pub author: String,
}

/// PR state information
#[derive(Debug, Clone, Default)]
pub struct PrState {
    pub number: u32,
    pub state: String,
    pub merged_at: Option<String>,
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
