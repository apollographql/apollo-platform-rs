//! Fake git operations for testing

use crate::core::services::GitOps;
use miette::{Result, miette};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// In-memory git operations for testing
///
/// Stores preset responses for git queries, enabling deterministic tests
/// without actual git operations.
#[derive(Default)]
pub struct FakeGitOps {
    /// Changed files to return from changed_files()
    changed_files: RefCell<Vec<String>>,
    /// Current branch name
    current_branch: RefCell<String>,
    /// Tags that exist
    tags: RefCell<HashSet<String>>,
    /// Branches that exist locally
    branches: RefCell<HashSet<String>>,
    /// Branches that exist on remote
    remote_branches: RefCell<HashSet<String>>,
    /// Git config values
    config: RefCell<HashMap<String, String>>,
    /// Diff output by base ref
    diffs: RefCell<HashMap<String, String>>,
    /// Commits created during test
    commits: RefCell<Vec<String>>,
}

impl FakeGitOps {
    pub fn new() -> Self {
        Self {
            current_branch: RefCell::new("main".to_string()),
            ..Default::default()
        }
    }

    /// Set the files that will be returned by changed_files()
    pub fn with_changed_files(self, files: impl IntoIterator<Item = impl Into<String>>) -> Self {
        *self.changed_files.borrow_mut() = files.into_iter().map(Into::into).collect();
        self
    }

    /// Set the current branch name
    pub fn with_current_branch(self, branch: impl Into<String>) -> Self {
        *self.current_branch.borrow_mut() = branch.into();
        self
    }

    /// Add existing tags
    pub fn with_tags(self, tags: impl IntoIterator<Item = impl Into<String>>) -> Self {
        *self.tags.borrow_mut() = tags.into_iter().map(Into::into).collect();
        self
    }

    /// Add existing local branches
    pub fn with_branches(self, branches: impl IntoIterator<Item = impl Into<String>>) -> Self {
        *self.branches.borrow_mut() = branches.into_iter().map(Into::into).collect();
        self
    }

    /// Add existing remote branches
    pub fn with_remote_branches(
        self,
        branches: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        *self.remote_branches.borrow_mut() = branches.into_iter().map(Into::into).collect();
        self
    }

    /// Set diff output for a specific base ref
    pub fn with_diff(self, base_ref: impl Into<String>, diff: impl Into<String>) -> Self {
        self.diffs
            .borrow_mut()
            .insert(base_ref.into(), diff.into());
        self
    }

    /// Get commits created during the test
    pub fn commits(&self) -> Vec<String> {
        self.commits.borrow().clone()
    }
}

impl GitOps for FakeGitOps {
    fn diff(&self, base_ref: &str) -> Result<String> {
        Ok(self
            .diffs
            .borrow()
            .get(base_ref)
            .cloned()
            .unwrap_or_default())
    }

    fn diff_path(&self, base_ref: &str, _path: &Path) -> Result<String> {
        self.diff(base_ref)
    }

    fn log(&self, _base_ref: &str, _path: Option<&Path>) -> Result<String> {
        Ok(String::new())
    }

    fn status_porcelain(&self) -> Result<String> {
        Ok(String::new())
    }

    fn tags(&self, pattern: &str) -> Result<Vec<String>> {
        let tags = self.tags.borrow();
        let pattern = pattern.replace('*', "");
        Ok(tags
            .iter()
            .filter(|t| t.contains(&pattern))
            .cloned()
            .collect())
    }

    fn branches(&self, pattern: &str) -> Result<Vec<String>> {
        let branches = self.branches.borrow();
        let pattern = pattern.replace('*', "");
        Ok(branches
            .iter()
            .filter(|b| b.contains(&pattern))
            .cloned()
            .collect())
    }

    fn remote_branches(&self, pattern: &str) -> Result<Vec<String>> {
        let branches = self.remote_branches.borrow();
        let pattern = pattern.replace('*', "");
        Ok(branches
            .iter()
            .filter(|b| b.contains(&pattern))
            .cloned()
            .collect())
    }

    fn current_branch(&self) -> Result<String> {
        Ok(self.current_branch.borrow().clone())
    }

    fn branch_exists(&self, name: &str) -> Result<bool> {
        Ok(self.branches.borrow().contains(name))
    }

    fn remote_branch_exists(&self, name: &str) -> Result<bool> {
        Ok(self.remote_branches.borrow().contains(name))
    }

    fn tag_exists(&self, tag: &str) -> Result<bool> {
        Ok(self.tags.borrow().contains(tag))
    }

    fn changed_files(&self, _base_ref: &str) -> Result<Vec<String>> {
        Ok(self.changed_files.borrow().clone())
    }

    fn config_get(&self, key: &str) -> Result<Option<String>> {
        Ok(self.config.borrow().get(key).cloned())
    }

    fn checkout(&self, branch: &str) -> Result<()> {
        if !self.branches.borrow().contains(branch) {
            return Err(miette!("Branch {} does not exist", branch));
        }
        *self.current_branch.borrow_mut() = branch.to_string();
        Ok(())
    }

    fn create_branch(&self, name: &str) -> Result<()> {
        self.branches.borrow_mut().insert(name.to_string());
        *self.current_branch.borrow_mut() = name.to_string();
        Ok(())
    }

    fn delete_branch(&self, name: &str) -> Result<()> {
        self.branches.borrow_mut().remove(name);
        Ok(())
    }

    fn add(&self, _path: &Path) -> Result<()> {
        Ok(())
    }

    fn add_all(&self) -> Result<()> {
        Ok(())
    }

    fn commit(&self, message: &str) -> Result<()> {
        self.commits.borrow_mut().push(message.to_string());
        Ok(())
    }

    fn commit_empty(&self, message: &str) -> Result<()> {
        self.commit(message)
    }

    fn create_tag(&self, tag: &str) -> Result<()> {
        self.tags.borrow_mut().insert(tag.to_string());
        Ok(())
    }

    fn merge(&self, _source: &str, message: &str) -> Result<()> {
        self.commits.borrow_mut().push(message.to_string());
        Ok(())
    }

    fn config_set(&self, key: &str, value: &str) -> Result<()> {
        self.config
            .borrow_mut()
            .insert(key.to_string(), value.to_string());
        Ok(())
    }

    fn fetch(&self) -> Result<()> {
        Ok(())
    }

    fn fetch_branch(&self, _name: &str) -> Result<()> {
        Ok(())
    }

    fn push(&self, _dry_run: bool) -> Result<()> {
        Ok(())
    }

    fn force_push(&self, _dry_run: bool) -> Result<()> {
        Ok(())
    }

    fn push_tag(&self, _tag: &str, _dry_run: bool) -> Result<()> {
        Ok(())
    }

    fn delete_remote_branch(&self, name: &str, _dry_run: bool) -> Result<()> {
        self.remote_branches.borrow_mut().remove(name);
        Ok(())
    }

    fn push_ref_as_branch(&self, _git_ref: &str, branch_name: &str, _dry_run: bool) -> Result<()> {
        self.remote_branches
            .borrow_mut()
            .insert(branch_name.to_string());
        Ok(())
    }

    fn configure_url_redirect(&self, _local_url: &str, _remote_url: &str) -> Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_changed_files() {
        let git = FakeGitOps::new().with_changed_files(["src/lib.rs", "Cargo.toml"]);

        let files = git.changed_files("origin/main").unwrap();
        assert_eq!(files, vec!["src/lib.rs", "Cargo.toml"]);
    }

    #[test]
    fn test_current_branch() {
        let git = FakeGitOps::new().with_current_branch("feature/test");

        assert_eq!(git.current_branch().unwrap(), "feature/test");
    }

    #[test]
    fn test_tag_exists() {
        let git = FakeGitOps::new().with_tags(["v1.0.0", "v2.0.0"]);

        assert!(git.tag_exists("v1.0.0").unwrap());
        assert!(!git.tag_exists("v3.0.0").unwrap());
    }

    #[test]
    fn test_branch_operations() {
        let git = FakeGitOps::new().with_branches(["main", "develop"]);

        assert!(git.branch_exists("main").unwrap());
        assert!(!git.branch_exists("feature").unwrap());

        git.create_branch("feature").unwrap();
        assert!(git.branch_exists("feature").unwrap());
        assert_eq!(git.current_branch().unwrap(), "feature");
    }

    #[test]
    fn test_commit_tracking() {
        let git = FakeGitOps::new();

        git.commit("feat: add feature").unwrap();
        git.commit("fix: bug fix").unwrap();

        let commits = git.commits();
        assert_eq!(commits.len(), 2);
        assert_eq!(commits[0], "feat: add feature");
    }
}
