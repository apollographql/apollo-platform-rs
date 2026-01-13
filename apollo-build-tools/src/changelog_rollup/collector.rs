//! Changelog entry collector

use super::entry::{ChangelogEntry, PrMetadata};
use crate::services::{Context, FileOps, GitOps, GithubOps};
use crate::support::changeset;
use crate::support::commit_types::ChangeType;
use chrono::{DateTime, Utc};
use miette::{IntoDiagnostic, Result, bail};
use regex::Regex;
use std::path::{Path, PathBuf};

/// Collector for changelog entries from a crate's changelog directory
pub struct ChangelogCollector<'a> {
    workspace_root: PathBuf,
    git: &'a dyn GitOps,
    github: &'a dyn GithubOps,
    /// Precompiled regex for cherry-pick detection
    cherry_pick_regex: Regex,
    /// Precompiled regex for PR number extraction
    pr_number_regex: Regex,
}

impl<'a> ChangelogCollector<'a> {
    pub fn new(workspace_root: &Path) -> Self {
        // Legacy constructor for backwards compatibility - uses no-op stubs
        // that will fail gracefully (returning None/empty for PR metadata)
        Self {
            workspace_root: workspace_root.to_path_buf(),
            git: &NoOpGitOps,
            github: &NoOpGithubOps,
            cherry_pick_regex: Regex::new(r"cherry picked from commit ([a-f0-9]+)").unwrap(),
            pr_number_regex: Regex::new(r"\(#(\d+)\)").unwrap(),
        }
    }

    /// Create a collector with full context for git/github operations
    pub fn with_context(ctx: &'a Context) -> Self {
        Self {
            workspace_root: ctx.workspace_root().to_path_buf(),
            git: &*ctx.git,
            github: &*ctx.github,
            cherry_pick_regex: Regex::new(r"cherry picked from commit ([a-f0-9]+)").unwrap(),
            pr_number_regex: Regex::new(r"\(#(\d+)\)").unwrap(),
        }
    }

    /// Get the changesets directory for a crate
    ///
    /// `crate_path` can be either absolute or relative to workspace root
    pub fn changesets_dir(&self, crate_path: &Path) -> PathBuf {
        if crate_path.is_absolute() {
            crate_path.join("changesets")
        } else {
            self.workspace_root.join(crate_path).join("changesets")
        }
    }

    /// Collect all changeset entries for a crate
    ///
    /// `crate_path` can be either absolute or relative to workspace root
    pub fn collect(&self, crate_path: &Path, fs: &dyn FileOps) -> Result<Vec<ChangelogEntry>> {
        let changesets_dir = self.changesets_dir(crate_path);

        if !fs.exists(&changesets_dir) {
            return Ok(Vec::new());
        }

        let mut entries = Vec::new();

        for path in fs.read_dir(&changesets_dir)? {
            if path.extension().is_some_and(|ext| ext == "md") {
                match self.parse_changelog_file(&path, fs) {
                    Ok(changelog_entry) => entries.push(changelog_entry),
                    Err(e) => {
                        eprintln!("Warning: Failed to parse {}: {}", path.display(), e);
                    }
                }
            }
        }

        // Sort by date added
        entries.sort_by(|a, b| b.added_at.cmp(&a.added_at));

        Ok(entries)
    }

    /// Parse a single changelog file and extract its metadata
    fn parse_changelog_file(&self, file_path: &Path, fs: &dyn FileOps) -> Result<ChangelogEntry> {
        let content = fs.read(file_path)?;

        // Parse the changeset using the markdown-based parser
        let parsed = changeset::parse(&content)?;

        // Try to find the PR that added this file (may not exist for uncommitted files)
        let pr = self.find_pr_for_file(file_path).ok();

        // Get when the file was added (falls back to now for uncommitted files)
        let added_at = self
            .get_file_added_date(file_path)
            .unwrap_or_else(|_| Utc::now());

        let change_type = ChangeType::from_commit(&parsed.base_type, parsed.breaking);

        Ok(ChangelogEntry {
            file_path: file_path.to_path_buf(),
            description: parsed.frontmatter.description,
            body: parsed.body,
            breaking: parsed.breaking,
            change_type,
            pr,
            added_at,
            related_prs: parsed.frontmatter.related_prs,
        })
    }

    /// Find the PR that added a file by tracing git history
    fn find_pr_for_file(&self, file_path: &Path) -> Result<PrMetadata> {
        // Get the commit that added this file
        let commit_hash = self.git.log_file_commit(file_path)?.ok_or_else(|| {
            miette::miette!("No commit found that added file: {}", file_path.display())
        })?;

        self.build_pr_metadata(&commit_hash, file_path)
    }

    /// Build PR metadata from a commit hash
    fn build_pr_metadata(&self, commit_hash: &str, _file_path: &Path) -> Result<PrMetadata> {
        // Check if this commit is a cherry-pick
        let (is_cherry_pick, original_commit) = self.check_cherry_pick(commit_hash)?;

        // Get PR info from the commit (or original commit if cherry-picked)
        let commit_hash_owned = commit_hash.to_string();
        let pr_commit = if is_cherry_pick {
            original_commit.as_ref().unwrap_or(&commit_hash_owned)
        } else {
            &commit_hash_owned
        };

        // Try to extract PR info (including authors), fall back to commit-only metadata
        let (pr_number, pr_title, authors) = match self.extract_pr_from_commit(pr_commit) {
            Ok((num, title, authors)) => (Some(num), title, authors),
            Err(_) => {
                // Fall back to commit subject as title and git author
                let title = self.get_commit_subject(commit_hash)?;
                let authors = self.get_commit_author(commit_hash)?;
                (None, title, authors)
            }
        };

        let cherry_picked_from = if is_cherry_pick {
            // Try to get PR from original commit
            self.extract_pr_from_commit(original_commit.as_ref().unwrap_or(&commit_hash_owned))
                .ok()
                .map(|(num, _, _)| num)
        } else {
            None
        };

        Ok(PrMetadata {
            number: pr_number,
            title: pr_title,
            authors,
            commit_hash: commit_hash_owned,
            is_cherry_pick,
            cherry_picked_from,
        })
    }

    /// Get the commit subject line
    fn get_commit_subject(&self, commit_hash: &str) -> Result<String> {
        self.git.log_commit_subject(commit_hash)
    }

    /// Check if a commit is a cherry-pick and find the original commit
    fn check_cherry_pick(&self, commit_hash: &str) -> Result<(bool, Option<String>)> {
        let message = self.git.log_commit_message(commit_hash)?;

        // Look for "(cherry picked from commit <hash>)" pattern
        if let Some(line) = message
            .lines()
            .find(|l| l.contains("cherry picked from commit"))
            && let Some(captures) = self.cherry_pick_regex.captures(line)
        {
            let original_hash = captures.get(1).map(|m| m.as_str().to_string());
            return Ok((true, original_hash));
        }

        Ok((false, None))
    }

    /// Extract PR number, title, and authors from a commit message or GitHub API
    /// Returns (pr_number, title, authors)
    fn extract_pr_from_commit(&self, commit_hash: &str) -> Result<(u32, String, Vec<String>)> {
        let subject = self.git.log_commit_subject(commit_hash)?;

        // Try to extract PR number from subject line (e.g., "feat: something (#123)")
        if let Some(captures) = self.pr_number_regex.captures(&subject) {
            let pr_number: u32 = captures
                .get(1)
                .expect("Capture group 1 must exist")
                .as_str()
                .parse()
                .into_diagnostic()?;

            // Remove PR number from title for cleaner output
            let title = self
                .pr_number_regex
                .replace(&subject, "")
                .trim()
                .to_string();

            // Get authors from GitHub PR
            let authors = self.get_pr_authors(pr_number).unwrap_or_default();
            return Ok((pr_number, title, authors));
        }

        // Try using GitHub API to find PR for this commit (returns authors too)
        if let Ok((pr_number, pr_title, authors)) = self.find_pr_via_gh(commit_hash) {
            return Ok((pr_number, pr_title, authors));
        }

        // If no PR number found, bail
        bail!(
            "Could not extract PR number from commit {}: {}",
            &commit_hash[..8.min(commit_hash.len())],
            subject
        );
    }

    /// Find PR for a commit using GitHub API, returns (number, title, authors)
    pub fn find_pr_via_gh(&self, commit_hash: &str) -> Result<(u32, String, Vec<String>)> {
        let result = self
            .github
            .pr_search_by_commit(commit_hash)?
            .ok_or_else(|| {
                miette::miette!(
                    "No merged PR found for commit {}",
                    &commit_hash[..8.min(commit_hash.len())]
                )
            })?;

        let authors = if result.author.is_empty() {
            vec![]
        } else {
            vec![format!("@{}", result.author)]
        };

        Ok((result.number, result.title, authors))
    }

    /// Get PR author from GitHub by PR number
    fn get_pr_authors(&self, pr_number: u32) -> Result<Vec<String>> {
        match self.github.pr_author(pr_number)? {
            Some(author) if !author.is_empty() => Ok(vec![format!("@{}", author)]),
            _ => Ok(vec![]),
        }
    }

    /// Get author from git commit (fallback when PR info not available)
    fn get_commit_author(&self, commit_hash: &str) -> Result<Vec<String>> {
        // Try to get GitHub username from commit email
        let email = self.git.log_commit_author_email(commit_hash)?;

        // Try to extract GitHub username from noreply email patterns:
        // - username@users.noreply.github.com
        // - 12345678+username@users.noreply.github.com
        if email.ends_with("@users.noreply.github.com") {
            let local_part = email.split('@').next().unwrap_or("");
            // Handle id+username format
            let username = if let Some(plus_pos) = local_part.find('+') {
                &local_part[plus_pos + 1..]
            } else {
                local_part
            };
            if !username.is_empty() {
                return Ok(vec![format!("@{}", username)]);
            }
        }

        // Try to look up GitHub username by email via API
        if !email.is_empty()
            && let Ok(username) = self.lookup_github_username(&email)
        {
            return Ok(vec![format!("@{}", username)]);
        }

        // Fall back to git author name (without @ prefix since it's not a GitHub username)
        let author = self.git.log_commit_author_name(commit_hash)?;
        if author.is_empty() || author == "GitHub" {
            Ok(vec![])
        } else {
            // Return without @ since we couldn't confirm it's a GitHub username
            Ok(vec![author])
        }
    }

    /// Look up GitHub username by email using the GitHub API
    fn lookup_github_username(&self, email: &str) -> Result<String> {
        self.github
            .user_search_by_email(email)?
            .ok_or_else(|| miette::miette!("No GitHub user found for email"))
    }

    /// Get when a file was added to git
    fn get_file_added_date(&self, file_path: &Path) -> Result<DateTime<Utc>> {
        let date_str = self.git.log_file_date(file_path)?;

        match date_str {
            Some(s) if !s.is_empty() => DateTime::parse_from_rfc3339(&s)
                .map(|dt| dt.with_timezone(&Utc))
                .into_diagnostic(),
            _ => Ok(Utc::now()),
        }
    }
}

/// No-op GitOps for legacy constructor
struct NoOpGitOps;

impl GitOps for NoOpGitOps {
    fn diff(&self, _base_ref: &str) -> Result<String> {
        Ok(String::new())
    }
    fn log_file_commit(&self, _path: &Path) -> Result<Option<String>> {
        Ok(None)
    }
    fn log_commit_message(&self, _commit: &str) -> Result<String> {
        Ok(String::new())
    }
    fn log_commit_subject(&self, _commit: &str) -> Result<String> {
        Ok(String::new())
    }
    fn log_commit_author_email(&self, _commit: &str) -> Result<String> {
        Ok(String::new())
    }
    fn log_commit_author_name(&self, _commit: &str) -> Result<String> {
        Ok(String::new())
    }
    fn log_file_date(&self, _path: &Path) -> Result<Option<String>> {
        Ok(None)
    }
    fn log_commits(&self, _base_ref: &str) -> Result<Vec<(String, String)>> {
        Ok(vec![])
    }
    fn log_commits_with_files(
        &self,
        _base_ref: &str,
        _limit: usize,
    ) -> Result<Vec<(String, String, Vec<String>)>> {
        Ok(vec![])
    }
    fn tags_sorted(&self, _pattern: &str) -> Result<Vec<String>> {
        Ok(vec![])
    }
    fn diff_path(&self, _base_ref: &str, _path: &Path) -> Result<String> {
        Ok(String::new())
    }
    fn log(&self, _base_ref: &str, _path: Option<&Path>) -> Result<String> {
        Ok(String::new())
    }
    fn has_commit_matching(&self, _pattern: &str) -> Result<bool> {
        Ok(false)
    }
    fn status_porcelain(&self) -> Result<String> {
        Ok(String::new())
    }
    fn tags(&self, _pattern: &str) -> Result<Vec<String>> {
        Ok(vec![])
    }
    fn branches(&self, _pattern: &str) -> Result<Vec<String>> {
        Ok(vec![])
    }
    fn remote_branches(&self, _pattern: &str) -> Result<Vec<String>> {
        Ok(vec![])
    }
    fn current_branch(&self) -> Result<String> {
        Ok(String::new())
    }
    fn branch_exists(&self, _name: &str) -> Result<bool> {
        Ok(false)
    }
    fn remote_branch_exists(&self, _name: &str) -> Result<bool> {
        Ok(false)
    }
    fn tag_exists(&self, _tag: &str) -> Result<bool> {
        Ok(false)
    }
    fn changed_files(&self, _base_ref: &str) -> Result<Vec<String>> {
        Ok(vec![])
    }
    fn config_get(&self, _key: &str) -> Result<Option<String>> {
        Ok(None)
    }
    fn checkout(&self, _branch: &str) -> Result<()> {
        Ok(())
    }
    fn create_branch(&self, _name: &str) -> Result<()> {
        Ok(())
    }
    fn delete_branch(&self, _name: &str) -> Result<()> {
        Ok(())
    }
    fn add(&self, _path: &Path) -> Result<()> {
        Ok(())
    }
    fn add_all(&self) -> Result<()> {
        Ok(())
    }
    fn commit(&self, _message: &str) -> Result<()> {
        Ok(())
    }
    fn commit_empty(&self, _message: &str) -> Result<()> {
        Ok(())
    }
    fn create_tag(&self, _tag: &str) -> Result<()> {
        Ok(())
    }
    fn merge(&self, _source: &str, _message: &str) -> Result<()> {
        Ok(())
    }
    fn config_set(&self, _key: &str, _value: &str) -> Result<()> {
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
    fn delete_remote_branch(&self, _name: &str, _dry_run: bool) -> Result<()> {
        Ok(())
    }
    fn push_ref_as_branch(&self, _git_ref: &str, _branch_name: &str, _dry_run: bool) -> Result<()> {
        Ok(())
    }
    fn configure_url_redirect(&self, _local_url: &str, _remote_url: &str) -> Result<()> {
        Ok(())
    }
}

/// No-op GithubOps for legacy constructor
struct NoOpGithubOps;

impl GithubOps for NoOpGithubOps {
    fn repo_url(&self) -> Result<Option<String>> {
        Ok(None)
    }
    fn pr_view(&self, _pr_number: Option<u32>) -> Result<crate::services::PrInfo> {
        Ok(crate::services::PrInfo::default())
    }
    fn pr_list(&self, _base: &str, _head: &str) -> Result<Option<u32>> {
        Ok(None)
    }
    fn pr_create(&self, _base: &str, _head: &str, _title: &str, _body: &str) -> Result<String> {
        Ok(String::new())
    }
    fn workflow_run(&self, _workflow: &str, _inputs: &[(&str, &str)]) -> Result<()> {
        Ok(())
    }
    fn pr_search_by_commit(
        &self,
        _commit_hash: &str,
    ) -> Result<Option<crate::services::PrSearchResult>> {
        Ok(None)
    }
    fn pr_author(&self, _pr_number: u32) -> Result<Option<String>> {
        Ok(None)
    }
    fn user_search_by_email(&self, _email: &str) -> Result<Option<String>> {
        Ok(None)
    }
    fn pr_list_by_head(
        &self,
        _head: &str,
        _state: &str,
    ) -> Result<Option<crate::services::PrState>> {
        Ok(None)
    }
    fn pr_create_with_options(
        &self,
        _base: &str,
        _title: &str,
        _body: &str,
        _draft: bool,
    ) -> Result<String> {
        Ok(String::new())
    }
    fn pr_edit_title(&self, _pr_number: u32, _title: &str) -> Result<()> {
        Ok(())
    }
    fn release_create(&self, _tag: &str, _title: &str, _notes: &str) -> Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::{
        Context, FakeCargoOps, FakeCommit, FakeFileOps, FakeGitOps, FakeGithubOps, FakeMetadataOps,
        FakeSemverOps, PrSearchResult,
    };
    use std::path::PathBuf;

    #[test]
    fn test_changesets_dir_absolute_path() {
        let collector = ChangelogCollector::new(Path::new("/workspace"));
        let result = collector.changesets_dir(Path::new("/workspace/my-crate"));
        assert_eq!(result, PathBuf::from("/workspace/my-crate/changesets"));
    }

    #[test]
    fn test_changesets_dir_relative_path() {
        let collector = ChangelogCollector::new(Path::new("/workspace"));
        let result = collector.changesets_dir(Path::new("my-crate"));
        assert_eq!(result, PathBuf::from("/workspace/my-crate/changesets"));
    }

    #[test]
    fn test_collect_empty_when_no_directory() {
        let collector = ChangelogCollector::new(Path::new("/workspace"));
        let fs = FakeFileOps::new();

        let entries = collector
            .collect(Path::new("/workspace/my-crate"), &fs)
            .unwrap();

        assert!(entries.is_empty());
    }

    #[test]
    fn test_collect_empty_when_directory_exists_but_no_files() {
        let collector = ChangelogCollector::new(Path::new("/workspace"));
        let fs = FakeFileOps::new();
        fs.create_dir_all(Path::new("/workspace/my-crate/changesets"))
            .unwrap();

        let entries = collector
            .collect(Path::new("/workspace/my-crate"), &fs)
            .unwrap();

        assert!(entries.is_empty());
    }

    #[test]
    fn test_collect_skips_non_md_files() {
        let collector = ChangelogCollector::new(Path::new("/workspace"));
        let fs = FakeFileOps::with_files([
            (
                "/workspace/my-crate/changesets/readme.txt",
                "not a changeset",
            ),
            ("/workspace/my-crate/changesets/.gitkeep", ""),
        ]);

        let entries = collector
            .collect(Path::new("/workspace/my-crate"), &fs)
            .unwrap();

        assert!(entries.is_empty());
    }

    #[test]
    fn test_collect_parses_valid_changeset() {
        let collector = ChangelogCollector::new(Path::new("/workspace"));
        let fs = FakeFileOps::with_files([(
            "/workspace/my-crate/changesets/add-feature.md",
            r#"---
type: feat
description: add new feature
---

This is the body of the changeset.
"#,
        )]);

        let entries = collector
            .collect(Path::new("/workspace/my-crate"), &fs)
            .unwrap();

        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].description, "add new feature");
        assert!(entries[0].body.contains("This is the body"));
        assert!(!entries[0].breaking);
    }

    #[test]
    fn test_collect_parses_breaking_changeset() {
        let collector = ChangelogCollector::new(Path::new("/workspace"));
        let fs = FakeFileOps::with_files([(
            "/workspace/my-crate/changesets/breaking.md",
            r#"---
type: feat!
description: breaking change
---
"#,
        )]);

        let entries = collector
            .collect(Path::new("/workspace/my-crate"), &fs)
            .unwrap();

        assert_eq!(entries.len(), 1);
        assert!(entries[0].breaking);
    }

    #[test]
    fn test_collect_multiple_changesets() {
        let collector = ChangelogCollector::new(Path::new("/workspace"));
        let fs = FakeFileOps::with_files([
            (
                "/workspace/my-crate/changesets/feature.md",
                "---\ntype: feat\ndescription: feature\n---\n",
            ),
            (
                "/workspace/my-crate/changesets/fix.md",
                "---\ntype: fix\ndescription: bugfix\n---\n",
            ),
            (
                "/workspace/my-crate/changesets/docs.md",
                "---\ntype: docs\ndescription: documentation\n---\n",
            ),
        ]);

        let entries = collector
            .collect(Path::new("/workspace/my-crate"), &fs)
            .unwrap();

        assert_eq!(entries.len(), 3);
    }

    #[test]
    fn test_collect_warns_on_invalid_changeset() {
        let collector = ChangelogCollector::new(Path::new("/workspace"));
        let fs = FakeFileOps::with_files([
            (
                "/workspace/my-crate/changesets/valid.md",
                "---\ntype: feat\ndescription: valid\n---\n",
            ),
            (
                "/workspace/my-crate/changesets/invalid.md",
                "not valid yaml frontmatter",
            ),
        ]);

        // Should succeed but skip invalid file (with warning printed to stderr)
        let entries = collector
            .collect(Path::new("/workspace/my-crate"), &fs)
            .unwrap();

        // Only the valid changeset should be collected
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].description, "valid");
    }

    #[test]
    fn test_with_context_collects_entries() {
        let git = FakeGitOps::new();
        let github = FakeGithubOps::new();

        let ctx = Context::test_with_all_fakes(
            git,
            FakeCargoOps::new(),
            github,
            FakeFileOps::new(), // Context gets its own fs
            FakeMetadataOps::new(),
            FakeSemverOps::new(),
        );

        // Use /test/workspace to match Context::test_with_all_fakes workspace_root
        let fs = FakeFileOps::with_files([(
            "/test/workspace/my-crate/changesets/feature.md",
            "---\ntype: feat\ndescription: new feature\n---\n",
        )]);

        let collector = ChangelogCollector::with_context(&ctx);
        let entries = collector.collect(Path::new("my-crate"), &fs).unwrap();

        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].description, "new feature");
    }

    #[test]
    fn test_with_context_finds_pr_for_file() {
        // Use /test/workspace to match Context::test_with_all_fakes workspace_root
        let file_path = PathBuf::from("/test/workspace/my-crate/changesets/feature.md");

        let git = FakeGitOps::new()
            .with_file_commit(&file_path, "abc123def456")
            .with_file_date(&file_path, "2024-01-15T10:30:00Z")
            .with_commit(
                "abc123def456",
                FakeCommit {
                    message: "feat: add feature (#42)\n\nSome body".to_string(),
                    subject: "feat: add feature (#42)".to_string(),
                    author_email: "author@example.com".to_string(),
                    author_name: "Author Name".to_string(),
                },
            );

        let github = FakeGithubOps::new().with_pr_author(42, "authorname");

        let ctx = Context::test_with_all_fakes(
            git,
            FakeCargoOps::new(),
            github,
            FakeFileOps::new(),
            FakeMetadataOps::new(),
            FakeSemverOps::new(),
        );

        let fs = FakeFileOps::with_files([(
            file_path.to_str().unwrap(),
            "---\ntype: feat\ndescription: add feature\n---\n",
        )]);

        let collector = ChangelogCollector::with_context(&ctx);
        let entries = collector.collect(Path::new("my-crate"), &fs).unwrap();

        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].description, "add feature");
        // PR metadata should be populated from the git/github fakes
        assert!(entries[0].pr.is_some());
        let pr = entries[0].pr.as_ref().unwrap();
        assert_eq!(pr.number, Some(42));
        assert_eq!(pr.authors, vec!["@authorname"]);
    }

    #[test]
    fn test_with_context_finds_pr_via_github_search() {
        // Use /test/workspace to match Context::test_with_all_fakes workspace_root
        let file_path = PathBuf::from("/test/workspace/my-crate/changesets/feature.md");

        // No PR number in commit subject - will fall back to GitHub search
        let git = FakeGitOps::new()
            .with_file_commit(&file_path, "abc123def456")
            .with_file_date(&file_path, "2024-01-15T10:30:00Z")
            .with_commit(
                "abc123def456",
                FakeCommit {
                    message: "feat: add feature".to_string(),
                    subject: "feat: add feature".to_string(),
                    author_email: "author@example.com".to_string(),
                    author_name: "Author Name".to_string(),
                },
            );

        let github = FakeGithubOps::new().with_pr_for_commit(
            "abc123def456",
            PrSearchResult {
                number: 99,
                title: "feat: add feature".to_string(),
                author: "searchauthor".to_string(),
            },
        );

        let ctx = Context::test_with_all_fakes(
            git,
            FakeCargoOps::new(),
            github,
            FakeFileOps::new(),
            FakeMetadataOps::new(),
            FakeSemverOps::new(),
        );

        let fs = FakeFileOps::with_files([(
            file_path.to_str().unwrap(),
            "---\ntype: feat\ndescription: add feature\n---\n",
        )]);

        let collector = ChangelogCollector::with_context(&ctx);
        let entries = collector.collect(Path::new("my-crate"), &fs).unwrap();

        assert_eq!(entries.len(), 1);
        assert!(entries[0].pr.is_some());
        let pr = entries[0].pr.as_ref().unwrap();
        assert_eq!(pr.number, Some(99));
        assert_eq!(pr.authors, vec!["@searchauthor"]);
    }
}
