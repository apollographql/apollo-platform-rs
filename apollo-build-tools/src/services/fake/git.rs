//! Fake git operations for testing

use crate::policy::pattern::matches;
use crate::services::GitOps;
use miette::{IntoDiagnostic, Result, miette};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// Commit metadata for testing
#[derive(Clone, Default)]
pub struct FakeCommit {
    pub message: String,
    pub subject: String,
    pub author_email: String,
    pub author_name: String,
}

#[derive(Default)]
struct FakeGitState {
    changed_files: Vec<String>,
    current_branch: String,
    tags: HashSet<String>,
    branches: HashSet<String>,
    remote_branches: HashSet<String>,
    config: HashMap<String, String>,
    diffs: HashMap<String, String>,
    commits: Vec<String>,
    commit_shas: HashSet<String>,
    log_commits_data: Vec<(String, String)>,
    file_commits: HashMap<PathBuf, String>,
    commit_metadata: HashMap<String, FakeCommit>,
    file_dates: HashMap<PathBuf, String>,
    status_output: String,
    file_contents: HashMap<String, String>,
    equivalent_commits: Vec<String>,
    merge_conflicts: Vec<String>,
    pushed_tags: Vec<String>,
    tag_targets: HashMap<String, String>,
    protected_remote_branches: HashSet<String>,
    protected_local_branches: HashSet<String>,
    remote_heads: HashMap<String, String>,
    histories: HashMap<String, Vec<(String, Vec<String>)>>,
}

impl FakeGitState {
    /// Deterministic hash for the `n`th recorded commit (0 before any commit).
    fn sha(n: usize) -> String {
        format!("{n:040x}")
    }

    fn record_commit(&mut self, message: &str) {
        self.commits.push(message.to_string());
        self.commit_shas.insert(Self::sha(self.commits.len()));
    }
}

/// In-memory git operations for testing
///
/// Stores preset responses for git queries, enabling deterministic tests
/// without actual git operations.
///
/// Clone the fake before passing it to `Context` to retain a handle for
/// state inspection after commands run:
/// ```ignore
/// let git = FakeGitOps::new().with_branches(["main"]);
/// let git_ref = git.clone();
/// let ctx = Context::test_with_all_fakes(git, ...);
/// cmd.run(&ctx).unwrap();
/// assert!(git_ref.pushed_tags().contains(&"my-crate@1.0.0".into()));
/// ```
#[derive(Clone, Default)]
pub struct FakeGitOps {
    state: Rc<RefCell<FakeGitState>>,
}

impl FakeGitOps {
    pub fn new() -> Self {
        Self {
            state: Rc::new(RefCell::new(FakeGitState {
                current_branch: "main".to_string(),
                config: HashMap::from([(
                    "remote.origin.url".to_string(),
                    "https://github.com/test/repo".to_string(),
                )]),
                ..Default::default()
            })),
        }
    }

    pub fn with_changed_files(self, files: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.state.borrow_mut().changed_files = files.into_iter().map(Into::into).collect();
        self
    }

    /// Set a git config value, such as `remote.origin.url`.
    pub fn with_config(self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.state
            .borrow_mut()
            .config
            .insert(key.into(), value.into());
        self
    }

    pub fn with_current_branch(self, branch: impl Into<String>) -> Self {
        self.state.borrow_mut().current_branch = branch.into();
        self
    }

    pub fn with_tags(self, tags: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.state.borrow_mut().tags = tags.into_iter().map(Into::into).collect();
        self
    }

    pub fn with_branches(self, branches: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.state.borrow_mut().branches = branches.into_iter().map(Into::into).collect();
        self
    }

    pub fn with_remote_branches(
        self,
        branches: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        self.state.borrow_mut().remote_branches = branches.into_iter().map(Into::into).collect();
        self
    }

    pub fn with_diff(self, base_ref: impl Into<String>, diff: impl Into<String>) -> Self {
        self.state
            .borrow_mut()
            .diffs
            .insert(base_ref.into(), diff.into());
        self
    }

    pub fn with_status(self, status: impl Into<String>) -> Self {
        self.state.borrow_mut().status_output = status.into();
        self
    }

    pub fn with_file_commit(self, path: impl Into<PathBuf>, commit: impl Into<String>) -> Self {
        self.state
            .borrow_mut()
            .file_commits
            .insert(path.into(), commit.into());
        self
    }

    pub fn with_commit(self, hash: impl Into<String>, commit: FakeCommit) -> Self {
        self.state
            .borrow_mut()
            .commit_metadata
            .insert(hash.into(), commit);
        self
    }

    pub fn with_file_date(self, path: impl Into<PathBuf>, date: impl Into<String>) -> Self {
        self.state
            .borrow_mut()
            .file_dates
            .insert(path.into(), date.into());
        self
    }

    pub fn with_log_commits(
        self,
        commits: impl IntoIterator<Item = (impl Into<String>, impl Into<String>)>,
    ) -> Self {
        self.state.borrow_mut().log_commits_data = commits
            .into_iter()
            .map(|(h, m)| (h.into(), m.into()))
            .collect();
        self
    }

    /// Makes the next merge stop with conflicts in `paths`.
    pub fn with_merge_conflicts(self, paths: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.state.borrow_mut().merge_conflicts = paths.into_iter().map(Into::into).collect();
        self
    }

    /// Marks remote branches as blocked from deletion, simulating a GitHub
    /// ruleset that rejects the delete.
    pub fn with_protected_remote_branches(
        self,
        branches: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        self.state.borrow_mut().protected_remote_branches =
            branches.into_iter().map(Into::into).collect();
        self
    }

    /// Marks local branches as blocked from deletion, e.g. because they are
    /// checked out in another worktree.
    pub fn with_protected_local_branches(
        self,
        branches: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        self.state.borrow_mut().protected_local_branches =
            branches.into_iter().map(Into::into).collect();
        self
    }

    pub fn with_file_content(
        self,
        base_ref: impl Into<String>,
        path: impl Into<String>,
        content: impl Into<String>,
    ) -> Self {
        let key = format!("{}:{}", base_ref.into(), path.into());
        self.state
            .borrow_mut()
            .file_contents
            .insert(key, content.into());
        self
    }

    /// Commits `equivalent_commits()` reports, whatever refs it is asked about.
    pub fn with_equivalent_commits(
        self,
        commits: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        self.state.borrow_mut().equivalent_commits = commits.into_iter().map(Into::into).collect();
        self
    }

    /// Put branch `name` on origin, pointing at `sha`.
    pub fn with_remote_branch_head(self, name: impl Into<String>, sha: impl Into<String>) -> Self {
        let name = name.into();
        let mut state = self.state.borrow_mut();
        state.remote_branches.insert(name.clone());
        state.remote_heads.insert(name, sha.into());
        drop(state);
        self
    }

    /// The commits reachable from `head`, each with the refs it is also reachable from,
    /// for `commits_not_in()`.
    pub fn with_history<'a>(
        self,
        head: impl Into<String>,
        commits: impl IntoIterator<Item = (&'a str, &'a [&'a str])>,
    ) -> Self {
        let commits = commits
            .into_iter()
            .map(|(sha, refs)| {
                (
                    sha.to_string(),
                    refs.iter().map(|r| r.to_string()).collect(),
                )
            })
            .collect();
        self.state
            .borrow_mut()
            .histories
            .insert(head.into(), commits);
        self
    }

    /// Branches that currently exist on origin.
    pub fn remote_branches_snapshot(&self) -> Vec<String> {
        let mut branches: Vec<String> = self
            .state
            .borrow()
            .remote_branches
            .iter()
            .cloned()
            .collect();
        branches.sort();
        branches
    }

    /// Tags pushed via `push_tag()`.
    pub fn pushed_tags(&self) -> Vec<String> {
        self.state.borrow().pushed_tags.clone()
    }

    /// Commits recorded via `commit()` and `merge()`.
    pub fn commits(&self) -> Vec<String> {
        self.state.borrow().commits.clone()
    }

    /// The branch or commit that was checked out when `tag` was created.
    pub fn tag_target(&self, tag: &str) -> Option<String> {
        self.state.borrow().tag_targets.get(tag).cloned()
    }

    /// Branches that currently exist locally.
    pub fn branches_snapshot(&self) -> Vec<String> {
        self.state.borrow().branches.iter().cloned().collect()
    }
}

impl GitOps for FakeGitOps {
    fn diff(&self, base_ref: &str) -> Result<String> {
        Ok(self
            .state
            .borrow()
            .diffs
            .get(base_ref)
            .cloned()
            .unwrap_or_default())
    }

    fn log_file_commit(&self, path: &Path) -> Result<Option<String>> {
        Ok(self.state.borrow().file_commits.get(path).cloned())
    }

    fn log_commit_message(&self, commit: &str) -> Result<String> {
        Ok(self
            .state
            .borrow()
            .commit_metadata
            .get(commit)
            .map(|c| c.message.clone())
            .unwrap_or_default())
    }

    fn log_commit_subject(&self, commit: &str) -> Result<String> {
        Ok(self
            .state
            .borrow()
            .commit_metadata
            .get(commit)
            .map(|c| c.subject.clone())
            .unwrap_or_default())
    }

    fn log_commit_author_email(&self, commit: &str) -> Result<String> {
        Ok(self
            .state
            .borrow()
            .commit_metadata
            .get(commit)
            .map(|c| c.author_email.clone())
            .unwrap_or_default())
    }

    fn log_commit_author_name(&self, commit: &str) -> Result<String> {
        Ok(self
            .state
            .borrow()
            .commit_metadata
            .get(commit)
            .map(|c| c.author_name.clone())
            .unwrap_or_default())
    }

    fn log_file_date(&self, path: &Path) -> Result<Option<String>> {
        Ok(self.state.borrow().file_dates.get(path).cloned())
    }

    fn log_commits(&self, _base_ref: &str) -> Result<Vec<(String, String)>> {
        Ok(self.state.borrow().log_commits_data.clone())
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

    fn status_porcelain(&self) -> Result<String> {
        Ok(self.state.borrow().status_output.clone())
    }

    fn tags(&self, pattern: &str) -> Result<Vec<String>> {
        let state = self.state.borrow();
        Ok(state
            .tags
            .iter()
            .filter(|tag| matches(pattern, tag))
            .cloned()
            .collect())
    }

    fn branches(&self, pattern: &str) -> Result<Vec<String>> {
        let state = self.state.borrow();
        let prefix = pattern.replace('*', "");
        Ok(state
            .branches
            .iter()
            .filter(|b| b.contains(&prefix))
            .cloned()
            .collect())
    }

    fn remote_branches(&self, pattern: &str) -> Result<Vec<String>> {
        let state = self.state.borrow();
        let prefix = pattern.replace('*', "");
        Ok(state
            .remote_branches
            .iter()
            .filter(|b| b.contains(&prefix))
            .cloned()
            .collect())
    }

    fn current_branch(&self) -> Result<String> {
        Ok(self.state.borrow().current_branch.clone())
    }

    fn head_sha(&self) -> Result<String> {
        Ok(FakeGitState::sha(self.state.borrow().commits.len()))
    }

    fn branch_exists(&self, name: &str) -> Result<bool> {
        Ok(self.state.borrow().branches.contains(name))
    }

    fn remote_branch_exists(&self, name: &str) -> Result<bool> {
        Ok(self.state.borrow().remote_branches.contains(name))
    }

    fn remote_branch_head(&self, name: &str) -> Result<Option<String>> {
        let state = self.state.borrow();
        Ok(state.remote_branches.contains(name).then(|| {
            state
                .remote_heads
                .get(name)
                .cloned()
                .unwrap_or_else(|| format!("{name}@head"))
        }))
    }

    fn tag_exists(&self, tag: &str) -> Result<bool> {
        Ok(self.state.borrow().tags.contains(tag))
    }

    fn changed_files(&self, _base_ref: &str) -> Result<Vec<String>> {
        Ok(self.state.borrow().changed_files.clone())
    }

    fn show_file(&self, git_ref: &str, path: &str) -> Result<String> {
        self.state
            .borrow()
            .file_contents
            .get(&format!("{git_ref}:{path}"))
            .cloned()
            .ok_or_else(|| miette!("no content for {path} at {git_ref}"))
    }

    fn show_file_if_exists(&self, rev: &str, path: &str) -> Result<Option<String>> {
        Ok(self
            .state
            .borrow()
            .file_contents
            .get(&format!("{rev}:{path}"))
            .cloned())
    }

    fn config_get(&self, key: &str) -> Result<Option<String>> {
        Ok(self.state.borrow().config.get(key).cloned())
    }

    fn checkout(&self, branch: &str) -> Result<()> {
        let mut state = self.state.borrow_mut();
        if !state.branches.contains(branch) && !state.commit_shas.contains(branch) {
            return Err(miette!("Branch {} does not exist", branch));
        }
        state.current_branch = branch.to_string();
        Ok(())
    }

    fn create_branch(&self, name: &str) -> Result<()> {
        let mut state = self.state.borrow_mut();
        state.branches.insert(name.to_string());
        state.current_branch = name.to_string();
        Ok(())
    }

    fn delete_branch(&self, name: &str) -> Result<()> {
        if self.state.borrow().protected_local_branches.contains(name) {
            return Err(miette!(
                "error: Cannot delete branch '{}' checked out at another worktree",
                name
            ));
        }
        self.state.borrow_mut().branches.remove(name);
        Ok(())
    }

    fn add_all(&self) -> Result<()> {
        Ok(())
    }

    fn commit(&self, message: &str) -> Result<()> {
        self.state.borrow_mut().record_commit(message);
        Ok(())
    }

    fn commit_empty(&self, message: &str) -> Result<()> {
        self.commit(message)
    }

    fn create_tag(&self, tag: &str) -> Result<()> {
        let mut state = self.state.borrow_mut();
        let target = state.current_branch.clone();
        state.tags.insert(tag.to_string());
        state.tag_targets.insert(tag.to_string(), target);
        Ok(())
    }

    fn merge(&self, source: &str, message: &str) -> Result<()> {
        if !self.state.borrow().merge_conflicts.is_empty() {
            miette::bail!("Simulated merge conflict when merging {}", source);
        }
        self.state.borrow_mut().record_commit(message);
        Ok(())
    }

    fn equivalent_commits(&self, _upstream: &str, _head: &str) -> Result<Vec<String>> {
        Ok(self.state.borrow().equivalent_commits.clone())
    }

    fn commits_not_in(&self, head: &str, excluded: &[String]) -> Result<Vec<String>> {
        let state = self.state.borrow();
        Ok(state
            .histories
            .get(head)
            .into_iter()
            .flatten()
            .filter(|(_, refs)| !refs.iter().any(|r| excluded.contains(r)))
            .map(|(sha, _)| sha.clone())
            .collect())
    }

    fn merge_abort(&self) -> Result<()> {
        self.state.borrow_mut().merge_conflicts.clear();
        Ok(())
    }

    fn conflicted_paths(&self) -> Result<Vec<String>> {
        Ok(self.state.borrow().merge_conflicts.clone())
    }

    fn config_set(&self, key: &str, value: &str) -> Result<()> {
        self.state
            .borrow_mut()
            .config
            .insert(key.to_string(), value.to_string());
        Ok(())
    }

    fn fetch(&self) -> Result<()> {
        Ok(())
    }

    fn fetch_branch(&self, name: &str) -> Result<()> {
        let mut state = self.state.borrow_mut();
        if state.remote_branches.contains(name) {
            state.branches.insert(name.to_string());
        }
        Ok(())
    }

    fn push(&self, _dry_run: bool) -> Result<()> {
        Ok(())
    }

    fn force_push(&self, _dry_run: bool) -> Result<()> {
        Ok(())
    }

    fn push_tag(&self, tag: &str, _dry_run: bool) -> Result<()> {
        self.state.borrow_mut().pushed_tags.push(tag.to_string());
        Ok(())
    }

    fn delete_remote_branch(&self, name: &str, _dry_run: bool) -> Result<()> {
        if self.state.borrow().protected_remote_branches.contains(name) {
            return Err(miette!(
                "Changes must be made through a pull request. Ruleset violations: [\"release branches\"]"
            ));
        }
        self.state.borrow_mut().remote_branches.remove(name);
        Ok(())
    }
}
