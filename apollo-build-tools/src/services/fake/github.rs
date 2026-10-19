//! Fake GitHub operations for testing

use crate::services::{
    ApiResponse, GithubOps, PrInfo, PrSearchResult, PrState, ReleaseCreation, WriteMethod,
};
use miette::{Result, bail};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// Workflow inputs as key-value pairs
type WorkflowInputs = Vec<(String, String)>;

/// A REST API write: its method, path and body
pub type ApiWrite = (WriteMethod, String, Option<serde_json::Value>);

/// A GraphQL query: its operation name and variables
pub type GraphqlQuery = (String, Vec<(String, String)>);

/// Called with each successful write, so a test can change what later reads return
type WriteHook = Rc<dyn Fn(&FakeGithubOps, WriteMethod, &str, Option<&serde_json::Value>)>;

#[derive(Default)]
struct FakeGithubState {
    pr_info: Option<PrInfo>,
    pr_list_result: Option<u32>,
    pr_states_by_head: HashMap<String, PrState>,
    created_prs: Vec<(String, String, String, String)>,
    edited_pr_bodies: Vec<(u32, String)>,
    created_releases: Vec<(String, String, String)>,
    existing_releases: HashSet<String>,
    failing_releases: HashSet<String>,
    triggered_workflows: Vec<(String, WorkflowInputs)>,
    pr_search_results: HashMap<String, PrSearchResult>,
    pr_authors: HashMap<u32, String>,
    api_responses: HashMap<String, ApiResponse>,
    graphql_responses: HashMap<String, ApiResponse>,
    graphql_queries: Vec<GraphqlQuery>,
    api_writes: Vec<ApiWrite>,
    api_write_errors: HashMap<(WriteMethod, String), ApiResponse>,
    api_write_hook: Option<WriteHook>,
}

/// In-memory GitHub operations for testing
///
/// Clone before passing to `Context` to retain a handle for assertions:
/// ```ignore
/// let github = FakeGithubOps::new();
/// let github_ref = github.clone();
/// let ctx = Context::test_with_all_fakes(..., github, ...);
/// cmd.run(&ctx).unwrap();
/// assert!(!github_ref.created_releases().is_empty());
/// ```
#[derive(Clone, Default)]
pub struct FakeGithubOps {
    state: Rc<RefCell<FakeGithubState>>,
}

impl FakeGithubOps {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_pr_info(self, pr: PrInfo) -> Self {
        self.state.borrow_mut().pr_info = Some(pr);
        self
    }

    pub fn with_pr_list_result(self, pr_number: u32) -> Self {
        self.state.borrow_mut().pr_list_result = Some(pr_number);
        self
    }

    pub fn with_pr_for_commit(self, commit: impl Into<String>, result: PrSearchResult) -> Self {
        self.state
            .borrow_mut()
            .pr_search_results
            .insert(commit.into(), result);
        self
    }

    pub fn with_pr_author(self, pr_number: u32, author: impl Into<String>) -> Self {
        self.state
            .borrow_mut()
            .pr_authors
            .insert(pr_number, author.into());
        self
    }

    pub fn with_pr_state_for_head(self, head: impl Into<String>, state: PrState) -> Self {
        self.state
            .borrow_mut()
            .pr_states_by_head
            .insert(head.into(), state);
        self
    }

    /// Report that a release for `tag` already exists.
    pub fn with_existing_release(self, tag: impl Into<String>) -> Self {
        self.state.borrow_mut().existing_releases.insert(tag.into());
        self
    }

    /// Fail any attempt to create a release for `tag`.
    pub fn with_failing_release(self, tag: impl Into<String>) -> Self {
        self.state.borrow_mut().failing_releases.insert(tag.into());
        self
    }

    /// Answer `api_get(path)` with this JSON body.
    pub fn with_api_response(self, path: impl Into<String>, body: serde_json::Value) -> Self {
        self.with_api(path, ApiResponse::Found(body))
    }

    /// Answer `api_get(path)` with this HTTP error status and no message.
    pub fn with_api_status(self, path: impl Into<String>, status: u16) -> Self {
        self.with_api_error(path, status, "")
    }

    /// Answer `api_get(path)` with this HTTP error status and message.
    pub fn with_api_error(
        self,
        path: impl Into<String>,
        status: u16,
        message: impl Into<String>,
    ) -> Self {
        let message = message.into();
        self.with_api(path, ApiResponse::Status { status, message })
    }

    fn with_api(self, path: impl Into<String>, response: ApiResponse) -> Self {
        self.state
            .borrow_mut()
            .api_responses
            .insert(path.into(), response);
        self
    }

    /// Answer the GraphQL query named `operation`, as in `query RepositoryMergeSettings(…)`,
    /// with this `data`.
    pub fn with_graphql_response(
        self,
        operation: impl Into<String>,
        data: serde_json::Value,
    ) -> Self {
        self.with_graphql_body(operation, serde_json::json!({ "data": data }))
    }

    /// Answer the GraphQL query named `operation` with this whole `body`, such
    /// as one carrying `errors` beside `data`.
    pub fn with_graphql_body(self, operation: impl Into<String>, body: serde_json::Value) -> Self {
        self.with_graphql(operation, ApiResponse::Found(body))
    }

    /// Answer the GraphQL query named `operation` with this HTTP error status and message.
    pub fn with_graphql_error(
        self,
        operation: impl Into<String>,
        status: u16,
        message: impl Into<String>,
    ) -> Self {
        let message = message.into();
        self.with_graphql(operation, ApiResponse::Status { status, message })
    }

    fn with_graphql(self, operation: impl Into<String>, response: ApiResponse) -> Self {
        self.state
            .borrow_mut()
            .graphql_responses
            .insert(operation.into(), response);
        self
    }

    /// GraphQL queries sent via `graphql()`, in order.
    pub fn graphql_queries(&self) -> Vec<GraphqlQuery> {
        self.state.borrow().graphql_queries.clone()
    }

    /// Answer `api_write(method, path, _)` with this HTTP error status and message,
    /// rather than success with no body.
    pub fn with_api_write_error(
        self,
        method: WriteMethod,
        path: impl Into<String>,
        status: u16,
        message: impl Into<String>,
    ) -> Self {
        let message = message.into();
        self.state.borrow_mut().api_write_errors.insert(
            (method, path.into()),
            ApiResponse::Status { status, message },
        );
        self
    }

    /// Call `hook` with the fake and each write that succeeds, after recording
    /// the write, so the hook can change what later reads return.
    pub fn on_api_write(
        self,
        hook: impl Fn(&FakeGithubOps, WriteMethod, &str, Option<&serde_json::Value>) + 'static,
    ) -> Self {
        self.state.borrow_mut().api_write_hook = Some(Rc::new(hook));
        self
    }

    /// Writes sent via `api_write()`, in order.
    pub fn api_writes(&self) -> Vec<ApiWrite> {
        self.state.borrow().api_writes.clone()
    }

    /// PRs created via `pr_create()`: (base, head, title, body).
    pub fn created_prs(&self) -> Vec<(String, String, String, String)> {
        self.state.borrow().created_prs.clone()
    }

    /// PR bodies edited via `pr_edit_body()`: (pr_number, body).
    pub fn edited_pr_bodies(&self) -> Vec<(u32, String)> {
        self.state.borrow().edited_pr_bodies.clone()
    }

    /// GitHub releases created via `release_create()`: (tag, title, notes).
    pub fn created_releases(&self) -> Vec<(String, String, String)> {
        self.state.borrow().created_releases.clone()
    }

    /// Workflows triggered via `workflow_run()`: (workflow_file, inputs).
    pub fn triggered_workflows(&self) -> Vec<(String, WorkflowInputs)> {
        self.state.borrow().triggered_workflows.clone()
    }
}

impl GithubOps for FakeGithubOps {
    fn repo_url(&self) -> Result<Option<String>> {
        Ok(None)
    }

    fn pr_view(&self, _pr_number: Option<u32>) -> Result<PrInfo> {
        self.state
            .borrow()
            .pr_info
            .clone()
            .ok_or_else(|| miette::miette!("no pull requests found for branch"))
    }

    fn pr_list(&self, _base: &str, _head: &str) -> Result<Option<u32>> {
        Ok(self.state.borrow().pr_list_result)
    }

    fn pr_create(&self, base: &str, head: &str, title: &str, body: &str) -> Result<String> {
        self.state.borrow_mut().created_prs.push((
            base.to_string(),
            head.to_string(),
            title.to_string(),
            body.to_string(),
        ));
        Ok("https://github.com/test/repo/pull/1".to_string())
    }

    fn workflow_run(&self, workflow: &str, inputs: &[(&str, &str)]) -> Result<()> {
        self.state.borrow_mut().triggered_workflows.push((
            workflow.to_string(),
            inputs
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
        ));
        Ok(())
    }

    fn pr_search_by_commit(&self, commit_hash: &str) -> Result<Option<PrSearchResult>> {
        Ok(self
            .state
            .borrow()
            .pr_search_results
            .get(commit_hash)
            .cloned())
    }

    fn pr_author(&self, pr_number: u32) -> Result<Option<String>> {
        Ok(self.state.borrow().pr_authors.get(&pr_number).cloned())
    }

    fn user_search_by_email(&self, _email: &str) -> Result<Option<String>> {
        Ok(None)
    }

    fn pr_list_by_head(&self, head: &str, _state: &str) -> Result<Option<PrState>> {
        Ok(self.state.borrow().pr_states_by_head.get(head).cloned())
    }

    fn pr_edit_body(&self, pr_number: u32, body: &str) -> Result<()> {
        self.state
            .borrow_mut()
            .edited_pr_bodies
            .push((pr_number, body.to_string()));
        Ok(())
    }

    fn release_create(&self, tag: &str, title: &str, notes: &str) -> Result<ReleaseCreation> {
        let mut state = self.state.borrow_mut();
        if state.failing_releases.contains(tag) {
            bail!("Failed to create release: HTTP 502");
        }
        if state.existing_releases.contains(tag) {
            return Ok(ReleaseCreation::AlreadyExists);
        }
        state
            .created_releases
            .push((tag.to_string(), title.to_string(), notes.to_string()));
        Ok(ReleaseCreation::Created)
    }

    fn api_get(&self, path: &str) -> Result<ApiResponse> {
        self.state
            .borrow()
            .api_responses
            .get(path)
            .cloned()
            .ok_or_else(|| miette::miette!("unexpected GitHub API read: {path}"))
    }

    fn graphql(&self, query: &str, variables: &[(&str, &str)]) -> Result<ApiResponse> {
        let operation: String = query
            .trim_start()
            .trim_start_matches("query")
            .trim_start()
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        let mut state = self.state.borrow_mut();
        state.graphql_queries.push((
            operation.clone(),
            variables
                .iter()
                .map(|(name, value)| (name.to_string(), value.to_string()))
                .collect(),
        ));
        state
            .graphql_responses
            .get(&operation)
            .cloned()
            .ok_or_else(|| miette::miette!("unexpected GitHub GraphQL query: {operation}"))
    }

    fn api_write(
        &self,
        method: WriteMethod,
        path: &str,
        body: Option<&serde_json::Value>,
    ) -> Result<ApiResponse> {
        let (response, hook) = {
            let mut state = self.state.borrow_mut();
            state
                .api_writes
                .push((method, path.to_string(), body.cloned()));
            let response = state
                .api_write_errors
                .get(&(method, path.to_string()))
                .cloned();
            (response, state.api_write_hook.clone())
        };
        if let Some(response) = response {
            return Ok(response);
        }
        if let Some(hook) = hook {
            hook(self, method, path, body);
        }
        Ok(ApiResponse::Found(serde_json::Value::Null))
    }
}
