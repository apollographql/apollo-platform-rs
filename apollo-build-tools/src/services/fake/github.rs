//! Fake GitHub operations for testing

use crate::services::{GithubOps, PrInfo, PrSearchResult, PrState};
use miette::Result;
use std::cell::RefCell;
use std::collections::HashMap;

/// Workflow inputs as key-value pairs
type WorkflowInputs = Vec<(String, String)>;

/// In-memory GitHub operations for testing
#[derive(Default)]
pub struct FakeGithubOps {
    /// PR info to return from pr_view
    pr_info: RefCell<Option<PrInfo>>,
    /// PR number to return from pr_list
    pr_list_result: RefCell<Option<u32>>,
    /// PR state by head branch
    pr_states_by_head: RefCell<HashMap<String, PrState>>,
    /// Created PRs (base, head, title, body)
    created_prs: RefCell<Vec<(String, String, String, String)>>,
    /// Created PRs with options (base, title, body, draft)
    created_prs_with_options: RefCell<Vec<(String, String, String, bool)>>,
    /// Edited PR titles (pr_number, new_title)
    edited_pr_titles: RefCell<Vec<(u32, String)>>,
    /// Created releases (tag, title, notes)
    created_releases: RefCell<Vec<(String, String, String)>>,
    /// Triggered workflows (workflow, inputs)
    triggered_workflows: RefCell<Vec<(String, WorkflowInputs)>>,
    /// PR search results by commit hash
    pr_search_results: RefCell<HashMap<String, PrSearchResult>>,
    /// PR authors by PR number
    pr_authors: RefCell<HashMap<u32, String>>,
}

impl FakeGithubOps {
    pub fn new() -> Self {
        Self::default()
    }

    /// Set the PR info to return from pr_view
    pub fn with_pr_info(self, pr: PrInfo) -> Self {
        *self.pr_info.borrow_mut() = Some(pr);
        self
    }

    /// Set the PR number to return from pr_list
    pub fn with_pr_list_result(self, pr_number: u32) -> Self {
        *self.pr_list_result.borrow_mut() = Some(pr_number);
        self
    }

    /// Get PRs created during the test
    pub fn created_prs(&self) -> Vec<(String, String, String, String)> {
        self.created_prs.borrow().clone()
    }

    /// Get workflows triggered during the test
    pub fn triggered_workflows(&self) -> Vec<(String, WorkflowInputs)> {
        self.triggered_workflows.borrow().clone()
    }

    /// Set a PR search result for a commit hash
    pub fn with_pr_for_commit(
        self,
        commit: impl Into<String>,
        result: PrSearchResult,
    ) -> Self {
        self.pr_search_results
            .borrow_mut()
            .insert(commit.into(), result);
        self
    }

    /// Set a PR author for a PR number
    pub fn with_pr_author(self, pr_number: u32, author: impl Into<String>) -> Self {
        self.pr_authors.borrow_mut().insert(pr_number, author.into());
        self
    }

    /// Set a PR state for a head branch
    pub fn with_pr_state_for_head(self, head: impl Into<String>, state: PrState) -> Self {
        self.pr_states_by_head.borrow_mut().insert(head.into(), state);
        self
    }
}

impl GithubOps for FakeGithubOps {
    fn repo_url(&self) -> Result<Option<String>> {
        Ok(None)
    }

    fn pr_view(&self, _pr_number: Option<u32>) -> Result<PrInfo> {
        self.pr_info
            .borrow()
            .clone()
            .ok_or_else(|| miette::miette!("no pull requests found for branch"))
    }

    fn pr_list(&self, _base: &str, _head: &str) -> Result<Option<u32>> {
        Ok(*self.pr_list_result.borrow())
    }

    fn pr_create(&self, base: &str, head: &str, title: &str, body: &str) -> Result<String> {
        self.created_prs.borrow_mut().push((
            base.to_string(),
            head.to_string(),
            title.to_string(),
            body.to_string(),
        ));
        Ok("https://github.com/test/repo/pull/1".to_string())
    }

    fn workflow_run(&self, workflow: &str, inputs: &[(&str, &str)]) -> Result<()> {
        self.triggered_workflows.borrow_mut().push((
            workflow.to_string(),
            inputs
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
        ));
        Ok(())
    }

    fn pr_search_by_commit(&self, commit_hash: &str) -> Result<Option<PrSearchResult>> {
        Ok(self.pr_search_results.borrow().get(commit_hash).cloned())
    }

    fn pr_author(&self, pr_number: u32) -> Result<Option<String>> {
        Ok(self.pr_authors.borrow().get(&pr_number).cloned())
    }

    fn user_search_by_email(&self, _email: &str) -> Result<Option<String>> {
        Ok(None)
    }

    fn pr_list_by_head(&self, head: &str, _state: &str) -> Result<Option<PrState>> {
        Ok(self.pr_states_by_head.borrow().get(head).cloned())
    }

    fn pr_create_with_options(
        &self,
        base: &str,
        title: &str,
        body: &str,
        draft: bool,
    ) -> Result<String> {
        self.created_prs_with_options.borrow_mut().push((
            base.to_string(),
            title.to_string(),
            body.to_string(),
            draft,
        ));
        Ok("https://github.com/test/repo/pull/1".to_string())
    }

    fn pr_edit_title(&self, pr_number: u32, title: &str) -> Result<()> {
        self.edited_pr_titles
            .borrow_mut()
            .push((pr_number, title.to_string()));
        Ok(())
    }

    fn release_create(&self, tag: &str, title: &str, notes: &str) -> Result<()> {
        self.created_releases.borrow_mut().push((
            tag.to_string(),
            title.to_string(),
            notes.to_string(),
        ));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pr_view() {
        let pr = PrInfo {
            number: 42,
            title: "test".to_string(),
            base_ref_name: "main".to_string(),
            body: String::new(),
        };
        let github = FakeGithubOps::new().with_pr_info(pr);

        let result = github.pr_view(Some(42)).unwrap();
        assert_eq!(result.number, 42);
        assert_eq!(result.title, "test");
    }

    #[test]
    fn test_pr_view_not_found() {
        let github = FakeGithubOps::new();
        let result = github.pr_view(None);
        assert!(result.is_err());
    }

    #[test]
    fn test_pr_list() {
        let github = FakeGithubOps::new().with_pr_list_result(123);
        let result = github.pr_list("main", "feature").unwrap();
        assert_eq!(result, Some(123));
    }

    #[test]
    fn test_pr_list_empty() {
        let github = FakeGithubOps::new();
        let result = github.pr_list("main", "feature").unwrap();
        assert_eq!(result, None);
    }

    #[test]
    fn test_pr_create() {
        let github = FakeGithubOps::new();

        let url = github
            .pr_create("main", "feature", "feat: test", "body")
            .unwrap();
        assert!(url.contains("pull/1"));

        let prs = github.created_prs();
        assert_eq!(prs.len(), 1);
        assert_eq!(prs[0].2, "feat: test");
    }

    #[test]
    fn test_workflow_run() {
        let github = FakeGithubOps::new();

        github
            .workflow_run("release.yml", &[("crate", "my-crate")])
            .unwrap();

        let workflows = github.triggered_workflows();
        assert_eq!(workflows.len(), 1);
        assert_eq!(workflows[0].0, "release.yml");
    }
}
