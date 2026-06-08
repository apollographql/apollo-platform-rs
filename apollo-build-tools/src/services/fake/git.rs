//! Fake git operations for testing

use crate::services::GitOps;
use miette::{Result, miette};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// Commit metadata for testing
#[derive(Clone, Default)]
pub struct FakeCommit {
    pub message: String,
    pub subject: String,
    pub author_email: String,
    pub author_name: String,
}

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
    /// Log commits (hash, message) pairs for log_commits
    log_commits_data: RefCell<Vec<(String, String)>>,
    /// File to commit hash mapping (for log_file_commit)
    file_commits: RefCell<HashMap<PathBuf, String>>,
    /// Commit metadata by hash
    commit_metadata: RefCell<HashMap<String, FakeCommit>>,
    /// File to date mapping (for log_file_date)
    file_dates: RefCell<HashMap<PathBuf, String>>,
    /// Status porcelain output (non-empty means uncommitted changes)
    status_output: RefCell<String>,
    /// File contents by "ref:path" key for show_file
    file_contents: RefCell<HashMap<String, String>>,
    /// Whether merge() should simulate a conflict failure
    merge_fails: RefCell<bool>,
    /// Tags pushed via push_tag()
    pushed_tags: RefCell<Vec<String>>,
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
        self.diffs.borrow_mut().insert(base_ref.into(), diff.into());
        self
    }

    /// Set status porcelain output (non-empty means uncommitted changes)
    pub fn with_status(self, status: impl Into<String>) -> Self {
        *self.status_output.borrow_mut() = status.into();
        self
    }

    /// Set the commit that added a file
    pub fn with_file_commit(self, path: impl Into<PathBuf>, commit: impl Into<String>) -> Self {
        self.file_commits
            .borrow_mut()
            .insert(path.into(), commit.into());
        self
    }

    /// Set commit metadata
    pub fn with_commit(self, hash: impl Into<String>, commit: FakeCommit) -> Self {
        self.commit_metadata
            .borrow_mut()
            .insert(hash.into(), commit);
        self
    }

    /// Set the date a file was added
    pub fn with_file_date(self, path: impl Into<PathBuf>, date: impl Into<String>) -> Self {
        self.file_dates
            .borrow_mut()
            .insert(path.into(), date.into());
        self
    }

    /// Set log commits data for log_commits()
    pub fn with_log_commits(
        self,
        commits: impl IntoIterator<Item = (impl Into<String>, impl Into<String>)>,
    ) -> Self {
        *self.log_commits_data.borrow_mut() = commits
            .into_iter()
            .map(|(h, m)| (h.into(), m.into()))
            .collect();
        self
    }

    /// Configure merge() to return a conflict error
    pub fn with_merge_failure(self) -> Self {
        *self.merge_fails.borrow_mut() = true;
        self
    }

    /// Return tags pushed via push_tag()
    pub fn pushed_tags(&self) -> Vec<String> {
        self.pushed_tags.borrow().clone()
    }

    /// Return commits recorded via commit() and merge()
    pub fn commits(&self) -> Vec<String> {
        self.commits.borrow().clone()
    }

    /// Set file content for show_file (key is "ref:path")
    pub fn with_file_content(
        self,
        base_ref: impl Into<String>,
        path: impl Into<String>,
        content: impl Into<String>,
    ) -> Self {
        let key = format!("{}:{}", base_ref.into(), path.into());
        self.file_contents.borrow_mut().insert(key, content.into());
        self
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

    fn log_file_commit(&self, path: &Path) -> Result<Option<String>> {
        Ok(self.file_commits.borrow().get(path).cloned())
    }

    fn log_commit_message(&self, commit: &str) -> Result<String> {
        Ok(self
            .commit_metadata
            .borrow()
            .get(commit)
            .map(|c| c.message.clone())
            .unwrap_or_default())
    }

    fn log_commit_subject(&self, commit: &str) -> Result<String> {
        Ok(self
            .commit_metadata
            .borrow()
            .get(commit)
            .map(|c| c.subject.clone())
            .unwrap_or_default())
    }

    fn log_commit_author_email(&self, commit: &str) -> Result<String> {
        Ok(self
            .commit_metadata
            .borrow()
            .get(commit)
            .map(|c| c.author_email.clone())
            .unwrap_or_default())
    }

    fn log_commit_author_name(&self, commit: &str) -> Result<String> {
        Ok(self
            .commit_metadata
            .borrow()
            .get(commit)
            .map(|c| c.author_name.clone())
            .unwrap_or_default())
    }

    fn log_file_date(&self, path: &Path) -> Result<Option<String>> {
        Ok(self.file_dates.borrow().get(path).cloned())
    }

    fn log_commits(&self, _base_ref: &str) -> Result<Vec<(String, String)>> {
        Ok(self.log_commits_data.borrow().clone())
    }

    fn log_commits_with_files(
        &self,
        _base_ref: &str,
        _limit: usize,
    ) -> Result<Vec<(String, String, Vec<String>)>> {
        Ok(Vec::new())
    }

    fn tags_sorted(&self, pattern: &str) -> Result<Vec<String>> {
        let mut matching = self.tags(pattern)?;
        matching.sort();
        matching.reverse();
        Ok(matching)
    }

    fn diff_path(&self, base_ref: &str, _path: &Path) -> Result<String> {
        self.diff(base_ref)
    }

    fn has_commit_matching(&self, pattern: &str) -> Result<bool> {
        // Check if any commit message contains the pattern
        let commits = self.log_commits_data.borrow();
        Ok(commits.iter().any(|(_, msg)| msg.contains(pattern)))
    }

    fn status_porcelain(&self) -> Result<String> {
        Ok(self.status_output.borrow().clone())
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

    fn show_file(&self, base_ref: &str, path: &str) -> Result<String> {
        let key = format!("{}:{}", base_ref, path);
        self.file_contents
            .borrow()
            .get(&key)
            .cloned()
            .ok_or_else(|| miette!("File not found: {}", key))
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

    fn merge(&self, source: &str, message: &str) -> Result<()> {
        if *self.merge_fails.borrow() {
            miette::bail!("Simulated merge conflict when merging {}", source);
        }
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

    fn push_tag(&self, tag: &str, _dry_run: bool) -> Result<()> {
        self.pushed_tags.borrow_mut().push(tag.to_string());
        Ok(())
    }

    fn delete_remote_branch(&self, name: &str, _dry_run: bool) -> Result<()> {
        self.remote_branches.borrow_mut().remove(name);
        Ok(())
    }
}
