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
    #[serde(default)]
    pub author: PrAuthor,
}

/// Account that opened a Pull Request
#[derive(Debug, Clone, Deserialize, Default)]
pub(crate) struct PrAuthor {
    /// GitHub login, such as `octocat`
    pub login: String,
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

/// Outcome of creating a GitHub release
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReleaseCreation {
    Created,
    /// A release for the tag already exists, e.g. when a release workflow is re-run
    AlreadyExists,
}

/// Outcome of a GitHub REST API request
#[derive(Debug, Clone)]
pub(crate) enum ApiResponse {
    /// The request succeeded with this JSON body, or `Value::Null` when the response had no body.
    Found(serde_json::Value),
    /// GitHub answered with an HTTP error status, such as 403 or 404, and this message.
    Status { status: u16, message: String },
}

/// A REST API method that changes something
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum WriteMethod {
    Post,
    Put,
    Patch,
    Delete,
}

impl WriteMethod {
    /// The HTTP method's name, such as `PATCH`
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Post => "POST",
            Self::Put => "PUT",
            Self::Patch => "PATCH",
            Self::Delete => "DELETE",
        }
    }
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
    fn release_create(&self, tag: &str, title: &str, notes: &str) -> Result<ReleaseCreation>;

    /// Read a REST API path, such as `repos/{owner}/{repo}/rulesets`
    ///
    /// HTTP error statuses are returned as [`ApiResponse::Status`]; only a
    /// failure to reach GitHub at all is an error.
    fn api_get(&self, path: &str) -> Result<ApiResponse>;

    /// Run a GraphQL `query` with string `variables`
    ///
    /// The body is returned as GitHub sent it: `data`, and `errors` when some
    /// fields couldn't be read. HTTP error statuses are returned as
    /// [`ApiResponse::Status`]; only a failure to reach GitHub at all is an
    /// error.
    fn graphql(&self, query: &str, variables: &[(&str, &str)]) -> Result<ApiResponse>;

    /// Send `body` to a REST API path with `method`, such as a `PATCH` to `repos/{owner}/{repo}`
    ///
    /// HTTP error statuses are returned as [`ApiResponse::Status`], and a
    /// response with no body, such as a `DELETE`'s, as `Found(Value::Null)`.
    /// Only a failure to reach GitHub at all is an error.
    fn api_write(
        &self,
        method: WriteMethod,
        path: &str,
        body: Option<&serde_json::Value>,
    ) -> Result<ApiResponse>;
}
