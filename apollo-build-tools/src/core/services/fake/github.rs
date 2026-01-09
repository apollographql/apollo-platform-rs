//! Fake GitHub operations for testing

use crate::core::services::GithubOps;
use miette::Result;
use std::cell::RefCell;

/// In-memory GitHub operations for testing
#[derive(Default)]
pub struct FakeGithubOps {
    /// Repository URL to return
    repo_url: RefCell<Option<String>>,
    /// PR view JSON to return
    pr_view_json: RefCell<String>,
    /// PR list JSON to return
    pr_list_json: RefCell<String>,
    /// Created PRs (base, head, title, body)
    created_prs: RefCell<Vec<(String, String, String, String)>>,
    /// Triggered workflows (workflow, inputs)
    triggered_workflows: RefCell<Vec<(String, Vec<(String, String)>)>>,
}

impl FakeGithubOps {
    pub fn new() -> Self {
        Self::default()
    }

    /// Set the repository URL to return
    pub fn with_repo_url(self, url: impl Into<String>) -> Self {
        *self.repo_url.borrow_mut() = Some(url.into());
        self
    }

    /// Set the PR view JSON to return
    pub fn with_pr_view(self, json: impl Into<String>) -> Self {
        *self.pr_view_json.borrow_mut() = json.into();
        self
    }

    /// Set the PR list JSON to return
    pub fn with_pr_list(self, json: impl Into<String>) -> Self {
        *self.pr_list_json.borrow_mut() = json.into();
        self
    }

    /// Get PRs created during the test
    pub fn created_prs(&self) -> Vec<(String, String, String, String)> {
        self.created_prs.borrow().clone()
    }

    /// Get workflows triggered during the test
    pub fn triggered_workflows(&self) -> Vec<(String, Vec<(String, String)>)> {
        self.triggered_workflows.borrow().clone()
    }
}

impl GithubOps for FakeGithubOps {
    fn repo_url(&self) -> Result<Option<String>> {
        Ok(self.repo_url.borrow().clone())
    }

    fn pr_view(&self, _pr_number: Option<u32>) -> Result<String> {
        Ok(self.pr_view_json.borrow().clone())
    }

    fn pr_list(&self, _base: &str, _head: &str) -> Result<String> {
        Ok(self.pr_list_json.borrow().clone())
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pr_view() {
        let github = FakeGithubOps::new().with_pr_view(r#"{"number": 42, "title": "test"}"#);

        let json = github.pr_view(Some(42)).unwrap();
        assert!(json.contains("42"));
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
