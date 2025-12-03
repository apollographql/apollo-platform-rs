//! File-based changelog rollup system
//!
//! This module handles collecting changeset entries from individual markdown files
//! in each crate's `changesets/` directory and rolling them up into a single
//! CHANGELOG.md at release time.

use crate::core::changeset;
use chrono::{DateTime, Utc};
use miette::{IntoDiagnostic, Result, bail};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

// Re-export ChangeType for backwards compatibility
pub use crate::core::commit_types::ChangeType;

/// Metadata about a PR or commit that introduced a changelog entry
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct PrMetadata {
    /// PR number (None if commit couldn't be linked to a PR)
    pub number: Option<u32>,
    /// PR title (or commit subject if no PR)
    pub title: String,
    /// Authors who contributed to the PR/commit
    pub authors: Vec<String>,
    /// The merge commit or cherry-pick commit
    pub commit_hash: String,
    /// Whether this was a cherry-pick
    pub is_cherry_pick: bool,
    /// Original PR number if this was cherry-picked from another PR
    pub cherry_picked_from: Option<u32>,
}

/// A single changelog entry parsed from a markdown file
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct ChangelogEntry {
    /// Path to the original markdown file
    pub file_path: PathBuf,
    /// The short description from frontmatter
    pub description: String,
    /// The body content after frontmatter (may be empty)
    pub body: String,
    /// Whether this is a breaking change
    pub breaking: bool,
    /// The change type (feat, fix, etc.)
    pub change_type: ChangeType,
    /// PR metadata (None for uncommitted files)
    pub pr: Option<PrMetadata>,
    /// When the file was added
    pub added_at: DateTime<Utc>,
    /// Related PR numbers from frontmatter
    #[serde(default)]
    pub related_prs: Vec<u32>,
}

/// Collector for changelog entries from a crate's changelog directory
pub(crate) struct ChangelogCollector {
    workspace_root: PathBuf,
    /// Precompiled regex for cherry-pick detection
    cherry_pick_regex: Regex,
    /// Precompiled regex for PR number extraction
    pr_number_regex: Regex,
}

impl ChangelogCollector {
    pub fn new(workspace_root: &Path) -> Self {
        Self {
            workspace_root: workspace_root.to_path_buf(),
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
    pub fn collect(&self, crate_path: &Path) -> Result<Vec<ChangelogEntry>> {
        let changesets_dir = self.changesets_dir(crate_path);

        if !changesets_dir.exists() {
            return Ok(Vec::new());
        }

        let mut entries = Vec::new();

        for entry in std::fs::read_dir(&changesets_dir).into_diagnostic()? {
            let entry = entry.into_diagnostic()?;
            let path = entry.path();

            if path.extension().is_some_and(|ext| ext == "md") {
                match self.parse_changelog_file(&path) {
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
    fn parse_changelog_file(&self, file_path: &Path) -> Result<ChangelogEntry> {
        let content = std::fs::read_to_string(file_path).into_diagnostic()?;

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
        let output = Command::new("git")
            .args([
                "log",
                "--follow",
                "--diff-filter=A",
                "--format=%H",
                "-1",
                "--",
            ])
            .arg(file_path)
            .current_dir(&self.workspace_root)
            .output()
            .into_diagnostic()?;

        if !output.status.success() {
            bail!(
                "Failed to find commit for file: {}",
                String::from_utf8_lossy(&output.stderr)
            );
        }

        let commit_hash = String::from_utf8_lossy(&output.stdout).trim().to_string();

        if commit_hash.is_empty() {
            bail!("No commit found that added file: {}", file_path.display());
        }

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
        let output = Command::new("git")
            .args(["log", "-1", "--format=%s", commit_hash])
            .current_dir(&self.workspace_root)
            .output()
            .into_diagnostic()?;

        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    }

    /// Check if a commit is a cherry-pick and find the original commit
    fn check_cherry_pick(&self, commit_hash: &str) -> Result<(bool, Option<String>)> {
        let output = Command::new("git")
            .args(["log", "-1", "--format=%B", commit_hash])
            .current_dir(&self.workspace_root)
            .output()
            .into_diagnostic()?;

        let message = String::from_utf8_lossy(&output.stdout);

        // Look for "(cherry picked from commit <hash>)" pattern
        if let Some(line) = message
            .lines()
            .find(|l| l.contains("cherry picked from commit"))
        {
            if let Some(captures) = self.cherry_pick_regex.captures(line) {
                let original_hash = captures.get(1).map(|m| m.as_str().to_string());
                return Ok((true, original_hash));
            }
        }

        Ok((false, None))
    }

    /// Extract PR number, title, and authors from a commit message or GitHub API
    /// Returns (pr_number, title, authors)
    fn extract_pr_from_commit(&self, commit_hash: &str) -> Result<(u32, String, Vec<String>)> {
        let output = Command::new("git")
            .args(["log", "-1", "--format=%s", commit_hash])
            .current_dir(&self.workspace_root)
            .output()
            .into_diagnostic()?;

        let subject = String::from_utf8_lossy(&output.stdout).trim().to_string();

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

        // Try using gh CLI to find PR for this commit (returns authors too)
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

    /// Find PR for a commit using gh CLI, returns (number, title, authors)
    fn find_pr_via_gh(&self, commit_hash: &str) -> Result<(u32, String, Vec<String>)> {
        let output = Command::new("gh")
            .args([
                "pr",
                "list",
                "--search",
                commit_hash,
                "--state",
                "merged",
                "--json",
                "number,title,author",
                "--limit",
                "1",
            ])
            .current_dir(&self.workspace_root)
            .output()
            .map_err(|e| miette::miette!("Failed to execute gh CLI: {} (is gh installed?)", e))?;

        if !output.status.success() {
            bail!(
                "gh pr list failed with status {}: {}",
                output.status,
                String::from_utf8_lossy(&output.stderr).trim()
            );
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        let prs: Vec<serde_json::Value> = serde_json::from_str(&stdout).into_diagnostic()?;

        if let Some(pr) = prs.first() {
            let number = pr["number"]
                .as_u64()
                .ok_or_else(|| miette::miette!("PR JSON missing 'number' field"))?;
            let title = pr["title"].as_str().unwrap_or("").to_string();
            let author = pr["author"]["login"].as_str().unwrap_or("").to_string();
            let authors = if author.is_empty() {
                vec![]
            } else {
                vec![format!("@{}", author)]
            };
            return Ok((number as u32, title, authors));
        }

        bail!(
            "No merged PR found for commit {}",
            &commit_hash[..8.min(commit_hash.len())]
        );
    }

    /// Get PR author from GitHub by PR number
    fn get_pr_authors(&self, pr_number: u32) -> Result<Vec<String>> {
        let output = Command::new("gh")
            .args(["pr", "view", &pr_number.to_string(), "--json", "author"])
            .current_dir(&self.workspace_root)
            .output()
            .map_err(|e| miette::miette!("Failed to execute gh CLI: {}", e))?;

        if !output.status.success() {
            // Fall back to empty if we can't get PR info
            return Ok(vec![]);
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        let pr: serde_json::Value = serde_json::from_str(&stdout).into_diagnostic()?;

        let author = pr["author"]["login"].as_str().unwrap_or("").to_string();
        if author.is_empty() {
            Ok(vec![])
        } else {
            Ok(vec![format!("@{}", author)])
        }
    }

    /// Get author from git commit (fallback when PR info not available)
    fn get_commit_author(&self, commit_hash: &str) -> Result<Vec<String>> {
        // Try to get GitHub username from commit email
        let output = Command::new("git")
            .args(["log", "-1", "--format=%ae", commit_hash])
            .current_dir(&self.workspace_root)
            .output()
            .into_diagnostic()?;

        let email = String::from_utf8_lossy(&output.stdout).trim().to_string();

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
        if !email.is_empty() {
            if let Ok(username) = self.lookup_github_username(&email) {
                return Ok(vec![format!("@{}", username)]);
            }
        }

        // Fall back to git author name (without @ prefix since it's not a GitHub username)
        let output = Command::new("git")
            .args(["log", "-1", "--format=%an", commit_hash])
            .current_dir(&self.workspace_root)
            .output()
            .into_diagnostic()?;

        let author = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if author.is_empty() || author == "GitHub" {
            Ok(vec![])
        } else {
            // Return without @ since we couldn't confirm it's a GitHub username
            Ok(vec![author])
        }
    }

    /// Look up GitHub username by email using the GitHub API
    fn lookup_github_username(&self, email: &str) -> Result<String> {
        let output = Command::new("gh")
            .args([
                "api",
                &format!("search/users?q={}+in:email", email),
                "--jq",
                ".items[0].login",
            ])
            .current_dir(&self.workspace_root)
            .output()
            .into_diagnostic()?;

        if !output.status.success() {
            bail!("GitHub API lookup failed");
        }

        let username = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if username.is_empty() {
            bail!("No GitHub user found for email");
        }

        Ok(username)
    }

    /// Get when a file was added to git
    fn get_file_added_date(&self, file_path: &Path) -> Result<DateTime<Utc>> {
        let output = Command::new("git")
            .args([
                "log",
                "--follow",
                "--diff-filter=A",
                "--format=%aI",
                "-1",
                "--",
            ])
            .arg(file_path)
            .current_dir(&self.workspace_root)
            .output()
            .into_diagnostic()?;

        let date_str = String::from_utf8_lossy(&output.stdout).trim().to_string();

        if date_str.is_empty() {
            return Ok(Utc::now());
        }

        DateTime::parse_from_rfc3339(&date_str)
            .map(|dt| dt.with_timezone(&Utc))
            .into_diagnostic()
    }
}

/// Parsed changelog structure for AST-based parsing
struct ParsedChangelog {
    /// Content before the target version section
    header: String,
    /// Sections within the target version (title -> entries)
    sections: HashMap<String, Vec<String>>,
    /// Content after the target version section (other versions)
    footer: String,
}

/// Generator for beautiful CHANGELOG.md files
pub(crate) struct ChangelogRollup {
    workspace_root: PathBuf,
    collector: ChangelogCollector,
    /// GitHub repository in "owner/repo" format
    github_repo: String,
}

impl ChangelogRollup {
    pub fn new(workspace_root: &Path) -> Self {
        let github_repo = Self::detect_github_repo(workspace_root);
        Self {
            workspace_root: workspace_root.to_path_buf(),
            collector: ChangelogCollector::new(workspace_root),
            github_repo,
        }
    }

    #[cfg(test)]
    fn new_with_repo(workspace_root: &Path, github_repo: &str) -> Self {
        Self {
            workspace_root: workspace_root.to_path_buf(),
            collector: ChangelogCollector::new(workspace_root),
            github_repo: github_repo.to_string(),
        }
    }

    /// Detect the GitHub repository from environment or git remote
    fn detect_github_repo(workspace_root: &Path) -> String {
        // First try GITHUB_REPOSITORY env var (set in GitHub Actions)
        if let Ok(repo) = std::env::var("GITHUB_REPOSITORY") {
            return repo;
        }

        // Fall back to parsing git remote
        if let Ok(output) = Command::new("git")
            .args(["remote", "get-url", "origin"])
            .current_dir(workspace_root)
            .output()
        {
            let url = String::from_utf8_lossy(&output.stdout).trim().to_string();
            // Parse owner/repo from various URL formats:
            // - git@github.com:owner/repo.git
            // - https://github.com/owner/repo.git
            // - https://github.com/owner/repo
            if let Some(repo) = Self::parse_github_repo_from_url(&url) {
                return repo;
            }
        }

        // Default fallback (should not happen in practice)
        "unknown/unknown".to_string()
    }

    /// Parse owner/repo from a GitHub URL
    fn parse_github_repo_from_url(url: &str) -> Option<String> {
        // SSH format: git@github.com:owner/repo.git
        if let Some(rest) = url.strip_prefix("git@github.com:") {
            let repo = rest.trim_end_matches(".git");
            return Some(repo.to_string());
        }

        // HTTPS format: https://github.com/owner/repo.git or https://github.com/owner/repo
        if let Some(rest) = url.strip_prefix("https://github.com/") {
            let repo = rest.trim_end_matches(".git");
            return Some(repo.to_string());
        }

        None
    }

    /// Get the GitHub URL base for this repository
    fn github_url(&self) -> String {
        format!("https://github.com/{}", self.github_repo)
    }

    /// Generate a changelog section for a version
    pub fn generate_version_changelog(&self, entries: &[ChangelogEntry], version: &str) -> String {
        let mut output = String::new();

        // Version header (no date - release date is unknown at rollup time)
        output.push_str(&format!("## [{}]\n\n", version));

        // Group entries by type
        let mut grouped: HashMap<ChangeType, Vec<&ChangelogEntry>> = HashMap::new();
        for entry in entries {
            grouped.entry(entry.change_type).or_default().push(entry);
        }

        // Sort groups by type order
        let mut types: Vec<_> = grouped.keys().collect();
        types.sort_by_key(|t| t.order());

        for change_type in types {
            if let Some(type_entries) = grouped.get(change_type) {
                output.push_str(&format!("### {}\n\n", change_type.section_title()));

                for entry in type_entries {
                    output.push_str(&self.format_entry(entry));
                    output.push('\n');
                }

                output.push('\n');
            }
        }

        output
    }

    /// Format a single changelog entry as a level-4 heading with PR link
    fn format_entry(&self, entry: &ChangelogEntry) -> String {
        let mut output = String::new();
        let github_url = self.github_url();

        // Create heading with PR link if available
        if let Some(ref pr) = entry.pr {
            let authors = if pr.authors.is_empty() {
                String::new()
            } else {
                format!(" by {}", pr.authors.join(", "))
            };

            if let Some(pr_number) = pr.number {
                // #### Description ([#123](url)) by author1, author2
                output.push_str(&format!(
                    "#### {} ([#{}]({}/pull/{})){}\n",
                    entry.description, pr_number, github_url, pr_number, authors
                ));
            } else {
                // No PR number - fall back to commit hash
                // #### Description (abc123) by author1, author2
                let short_hash = &pr.commit_hash[..7.min(pr.commit_hash.len())];
                output.push_str(&format!(
                    "#### {} ([{}]({}/commit/{})){}\n",
                    entry.description, short_hash, github_url, pr.commit_hash, authors
                ));
            }

            if pr.is_cherry_pick {
                if let Some(original) = pr.cherry_picked_from {
                    output.push_str(&format!(
                        "\n*Cherry-picked from [#{}]({}/pull/{})*\n",
                        original, github_url, original
                    ));
                }
            }
        } else {
            // No PR info - just heading
            output.push_str(&format!("#### {}\n", entry.description));
        }

        // Add body content if present
        if !entry.body.is_empty() {
            output.push('\n');
            output.push_str(&entry.body);
            output.push('\n');
        }

        // Add related PRs if present
        if !entry.related_prs.is_empty() {
            let links: Vec<String> = entry
                .related_prs
                .iter()
                .map(|pr| format!("[#{}]({}/pull/{})", pr, github_url, pr))
                .collect();
            output.push_str(&format!("\n*Related: {}*\n", links.join(", ")));
        }

        output
    }

    /// Roll up changelog entries into CHANGELOG.md
    pub fn rollup(&self, crate_path: &Path, version: &str, dry_run: bool) -> Result<String> {
        let entries = self.collector.collect(crate_path)?;

        if entries.is_empty() {
            return Ok("No changelog entries found.".to_string());
        }

        let new_section = self.generate_version_changelog(&entries, version);

        // Read existing CHANGELOG.md
        let changelog_path = self.workspace_root.join(crate_path).join("CHANGELOG.md");
        let existing_content = if changelog_path.exists() {
            std::fs::read_to_string(&changelog_path).into_diagnostic()?
        } else {
            self.generate_changelog_header(crate_path)
        };

        // Insert new section after header
        let updated_content = self.insert_version_section(&existing_content, &new_section);

        if dry_run {
            println!("Would update: {}", changelog_path.display());
            println!("\n--- New section ---\n{}", new_section);
            println!("--- End new section ---\n");

            println!("Would delete {} changelog files:", entries.len());
            for entry in &entries {
                println!("  - {}", entry.file_path.display());
            }
        } else {
            // Write updated CHANGELOG.md
            std::fs::write(&changelog_path, &updated_content).into_diagnostic()?;
            println!("Updated: {}", changelog_path.display());

            // Delete processed changelog files
            for entry in &entries {
                std::fs::remove_file(&entry.file_path).into_diagnostic()?;
                println!("Deleted: {}", entry.file_path.display());
            }
        }

        Ok(new_section)
    }

    /// Generate the header for a new CHANGELOG.md
    fn generate_changelog_header(&self, crate_path: &Path) -> String {
        let crate_name = crate_path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "Unknown".to_string());

        format!(
            r#"# Changelog

All notable changes to **{}** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

"#,
            crate_name
        )
    }

    /// Insert a new version section after the header
    fn insert_version_section(&self, existing: &str, new_section: &str) -> String {
        // Find the first ## heading (existing version)
        if let Some(pos) = existing.find("\n## ") {
            let (header, rest) = existing.split_at(pos + 1);
            format!("{}{}\n{}", header, new_section, rest)
        } else {
            // No existing versions, just append
            format!("{}{}", existing, new_section)
        }
    }

    /// Preview what the rollup would look like
    pub fn preview(&self, crate_path: &Path, version: &str) -> Result<String> {
        let entries = self.collector.collect(crate_path)?;

        if entries.is_empty() {
            return Ok("No changelog entries found.".to_string());
        }

        Ok(self.generate_version_changelog(&entries, version))
    }

    /// Smart merge changeset entries into an existing CHANGELOG.md
    ///
    /// This method is used when updating the final branch. It:
    /// 1. Parses the existing CHANGELOG.md to find the version section
    /// 2. Collects new entries from the changesets/ directory
    /// 3. Adds new entries to the appropriate section (sorted by type)
    /// 4. Preserves any manual edits to existing entries
    ///
    /// The key difference from `rollup` is that this preserves manually curated
    /// changelog text while adding new entries.
    pub fn smart_merge(&self, crate_path: &Path, version: &str) -> Result<()> {
        let entries = self.collector.collect(crate_path)?;

        if entries.is_empty() {
            return Ok(());
        }

        let changelog_path = self.workspace_root.join(crate_path).join("CHANGELOG.md");
        if !changelog_path.exists() {
            // No existing changelog, just do a regular rollup
            return self.rollup(crate_path, version, false).map(|_| ());
        }

        let existing_content = std::fs::read_to_string(&changelog_path).into_diagnostic()?;

        // Parse existing changelog to extract version sections
        let version_header = format!("## [{}]", version);

        if !existing_content.contains(&version_header) {
            // Version section doesn't exist, do a regular rollup
            return self.rollup(crate_path, version, false).map(|_| ());
        }

        // Find the version section and merge new entries
        let merged_content =
            self.merge_entries_into_changelog(&existing_content, &entries, version)?;

        // Write updated changelog
        std::fs::write(&changelog_path, merged_content).into_diagnostic()?;

        // Delete processed changelog files
        for entry in &entries {
            std::fs::remove_file(&entry.file_path).into_diagnostic()?;
        }

        Ok(())
    }

    /// Merge new entries into an existing changelog, preserving existing content
    fn merge_entries_into_changelog(
        &self,
        existing: &str,
        new_entries: &[ChangelogEntry],
        version: &str,
    ) -> Result<String> {
        let ast = markdown::to_mdast(existing, &markdown::ParseOptions::default())
            .map_err(|e| miette::miette!("Failed to parse changelog: {}", e))?;

        // Find the version section in the AST
        let version_pattern = format!("[{}]", version);
        let mut parsed = self.parse_changelog_ast(&ast, &version_pattern)?;

        // Group new entries by type
        let mut new_by_type: HashMap<ChangeType, Vec<&ChangelogEntry>> = HashMap::new();
        for entry in new_entries {
            new_by_type
                .entry(entry.change_type)
                .or_default()
                .push(entry);
        }

        // Merge new entries into existing sections
        for (change_type, entries) in new_by_type {
            let section_title = change_type.section_title().to_string();
            let section_entries = parsed.sections.entry(section_title.clone()).or_default();

            for entry in entries {
                let formatted = self.format_entry(entry);

                // Check if this entry already exists (by description)
                let exists = section_entries
                    .iter()
                    .any(|e| e.contains(&entry.description));

                if !exists {
                    section_entries.push(formatted);
                }
            }
        }

        // Rebuild the changelog
        let mut result = String::new();
        result.push_str(&parsed.header);
        result.push_str(&format!("## [{}]\n\n", version));

        // Sort sections by change type order
        let mut section_order: Vec<_> = parsed.sections.keys().collect();
        section_order.sort_by_key(|title| {
            if title.contains("Breaking") {
                0
            } else if title.contains("Features") {
                1
            } else if title.contains("Bug Fixes") {
                2
            } else {
                3
            }
        });

        for section_title in section_order {
            if let Some(entries) = parsed.sections.get(section_title) {
                if !entries.is_empty() {
                    result.push_str(&format!("### {}\n\n", section_title));
                    for entry in entries {
                        result.push_str(entry);
                        result.push('\n');
                    }
                    result.push('\n');
                }
            }
        }

        result.push_str(&parsed.footer);

        Ok(result)
    }

    /// Parse a changelog using the markdown AST
    fn parse_changelog_ast(
        &self,
        ast: &markdown::mdast::Node,
        version_pattern: &str,
    ) -> Result<ParsedChangelog> {
        use markdown::mdast::Node;

        let mut header = String::new();
        let mut sections: HashMap<String, Vec<String>> = HashMap::new();
        let mut footer = String::new();

        let root = match ast {
            Node::Root(r) => r,
            _ => bail!("Expected root node"),
        };

        #[derive(PartialEq)]
        enum ParseState {
            Before,
            Current,
            After,
        }

        let mut state = ParseState::Before;
        let mut current_section_title: Option<String> = None;
        // Track the current h4 entry being built (heading + body paragraphs)
        let mut current_entry: Option<String> = None;

        // Helper to flush current entry to section
        let flush_entry = |current_entry: &mut Option<String>,
                           current_section_title: &Option<String>,
                           sections: &mut HashMap<String, Vec<String>>| {
            if let (Some(entry), Some(section_title)) =
                (current_entry.take(), current_section_title.as_ref())
            {
                sections
                    .entry(section_title.clone())
                    .or_default()
                    .push(entry);
            }
        };

        for child in &root.children {
            match child {
                Node::Heading(h) if h.depth == 2 => {
                    // Version header (## [x.y.z])
                    // Flush any pending entry before changing state
                    flush_entry(&mut current_entry, &current_section_title, &mut sections);

                    let heading_text = extract_heading_text(child);
                    if heading_text.contains(version_pattern) {
                        state = ParseState::Current;
                    } else if state == ParseState::Current {
                        state = ParseState::After;
                        footer.push_str(&node_to_markdown(child));
                        footer.push('\n');
                    } else if state == ParseState::Before {
                        header.push_str(&node_to_markdown(child));
                        header.push('\n');
                    } else {
                        footer.push_str(&node_to_markdown(child));
                        footer.push('\n');
                    }
                }
                Node::Heading(h) if h.depth == 3 && state == ParseState::Current => {
                    // Section header (### Features, ### Bug Fixes, etc.)
                    // Flush any pending entry before changing section
                    flush_entry(&mut current_entry, &current_section_title, &mut sections);

                    let title = extract_heading_text(child);
                    current_section_title = Some(title);
                }
                Node::Heading(h) if h.depth == 4 && state == ParseState::Current => {
                    // Entry header (#### Description ([#123](url)) by author)
                    // Flush any previous entry
                    flush_entry(&mut current_entry, &current_section_title, &mut sections);

                    // Start a new entry with the heading
                    current_entry = Some(node_to_markdown(child));
                }
                Node::Heading(h) if h.depth == 1 => {
                    // Top-level heading (# Changelog)
                    if state == ParseState::Before {
                        header.push_str(&node_to_markdown(child));
                        header.push('\n');
                    } else {
                        footer.push_str(&node_to_markdown(child));
                        footer.push('\n');
                    }
                }
                Node::List(_) if state == ParseState::Current => {
                    // List items are changelog entries (old format compatibility)
                    // Flush any pending h4 entry first
                    flush_entry(&mut current_entry, &current_section_title, &mut sections);

                    if let Some(ref section_title) = current_section_title {
                        let entries = sections.entry(section_title.clone()).or_default();
                        extract_list_items(child, entries);
                    }
                }
                Node::Paragraph(_) if state == ParseState::Current && current_entry.is_some() => {
                    // Body paragraph for the current h4 entry
                    if let Some(ref mut entry) = current_entry {
                        entry.push('\n');
                        entry.push_str(&node_to_markdown(child));
                    }
                }
                Node::Paragraph(_) if state == ParseState::Before => {
                    header.push_str(&node_to_markdown(child));
                    header.push('\n');
                }
                _ if state == ParseState::After => {
                    footer.push_str(&node_to_markdown(child));
                    footer.push('\n');
                }
                _ => {}
            }
        }

        // Flush any remaining entry
        flush_entry(&mut current_entry, &current_section_title, &mut sections);

        Ok(ParsedChangelog {
            header,
            sections,
            footer,
        })
    }
}

/// Extract plain text from a heading node
fn extract_heading_text(node: &markdown::mdast::Node) -> String {
    use markdown::mdast::Node;

    match node {
        Node::Heading(h) => h
            .children
            .iter()
            .map(extract_text)
            .collect::<Vec<_>>()
            .join(""),
        _ => String::new(),
    }
}

/// Extract plain text from any node
fn extract_text(node: &markdown::mdast::Node) -> String {
    use markdown::mdast::Node;

    match node {
        Node::Text(t) => t.value.clone(),
        Node::InlineCode(c) => format!("`{}`", c.value),
        Node::Strong(s) => s
            .children
            .iter()
            .map(extract_text)
            .collect::<Vec<_>>()
            .join(""),
        Node::Emphasis(e) => e
            .children
            .iter()
            .map(extract_text)
            .collect::<Vec<_>>()
            .join(""),
        Node::Link(l) => l
            .children
            .iter()
            .map(extract_text)
            .collect::<Vec<_>>()
            .join(""),
        _ => String::new(),
    }
}

/// Extract list items as formatted strings
fn extract_list_items(node: &markdown::mdast::Node, entries: &mut Vec<String>) {
    use markdown::mdast::Node;

    if let Node::List(list) = node {
        for item in &list.children {
            if let Node::ListItem(_) = item {
                let text = node_to_markdown(item);
                // The node_to_markdown for ListItem includes the "- " prefix
                entries.push(text.trim().to_string());
            }
        }
    }
}

/// Convert a node back to markdown text
fn node_to_markdown(node: &markdown::mdast::Node) -> String {
    use markdown::mdast::Node;

    match node {
        Node::Heading(h) => {
            let prefix = "#".repeat(h.depth as usize);
            let text: String = h.children.iter().map(node_to_markdown).collect();
            format!("{} {}\n", prefix, text)
        }
        Node::Paragraph(p) => {
            let text: String = p.children.iter().map(node_to_markdown).collect();
            format!("{}\n", text)
        }
        Node::Text(t) => t.value.clone(),
        Node::Strong(s) => {
            let inner: String = s.children.iter().map(node_to_markdown).collect();
            format!("**{}**", inner)
        }
        Node::Emphasis(e) => {
            let inner: String = e.children.iter().map(node_to_markdown).collect();
            format!("*{}*", inner)
        }
        Node::InlineCode(c) => format!("`{}`", c.value),
        Node::Code(c) => {
            let lang = c.lang.as_deref().unwrap_or("");
            format!("```{}\n{}\n```\n", lang, c.value)
        }
        Node::Link(l) => {
            let text: String = l.children.iter().map(node_to_markdown).collect();
            format!("[{}]({})", text, l.url)
        }
        Node::List(list) => {
            let items: Vec<String> = list.children.iter().map(node_to_markdown).collect();
            items.join("")
        }
        Node::ListItem(li) => {
            let content: String = li.children.iter().map(node_to_markdown).collect();
            format!("- {}", content.trim())
        }
        Node::Break(_) => "\n".to_string(),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// Integration test for find_pr_via_gh - requires gh CLI and network access.
    /// Run with: cargo test -p apollo-build-tools -- --ignored test_find_pr_via_gh
    #[test]
    #[ignore]
    fn test_find_pr_via_gh() {
        let collector = ChangelogCollector::new(Path::new("."));
        // Test against a known commit from this repo
        // Commit 2dcc5a50658b469d113a83d7357857516f5b660e is from PR #53
        let result = collector.find_pr_via_gh("2dcc5a50658b469d113a83d7357857516f5b660e");
        assert!(result.is_ok(), "find_pr_via_gh failed: {:?}", result.err());
        let (pr_number, pr_title, authors) = result.unwrap();
        assert_eq!(pr_number, 53);
        assert_eq!(pr_title, "chore(apollo-errors): simple");
        assert_eq!(authors, vec!["@BrynCooke"]);
    }

    #[test]
    fn test_change_type_ordering() {
        assert!(ChangeType::Breaking.order() < ChangeType::Feature.order());
        assert!(ChangeType::Feature.order() < ChangeType::Fix.order());
        assert!(ChangeType::Fix.order() < ChangeType::Other.order());
    }

    #[test]
    fn test_change_type_from_conventional() {
        assert_eq!(ChangeType::from_commit("feat", false), ChangeType::Feature);
        assert_eq!(ChangeType::from_commit("fix", false), ChangeType::Fix);
        assert_eq!(ChangeType::from_commit("feat", true), ChangeType::Breaking);
        assert_eq!(
            ChangeType::from_commit("anything", true),
            ChangeType::Breaking
        );
    }

    fn make_entry(
        description: &str,
        body: &str,
        change_type: ChangeType,
        breaking: bool,
        pr: Option<PrMetadata>,
    ) -> ChangelogEntry {
        ChangelogEntry {
            file_path: PathBuf::from("test.md"),
            description: description.to_string(),
            body: body.to_string(),
            breaking,
            change_type,
            pr,
            added_at: Utc::now(),
            related_prs: vec![],
        }
    }

    fn make_pr(number: u32) -> PrMetadata {
        PrMetadata {
            number: Some(number),
            title: format!("PR #{}", number),
            authors: vec!["@author".to_string()],
            commit_hash: "abc1234".to_string(),
            is_cherry_pick: false,
            cherry_picked_from: None,
        }
    }

    fn make_commit_only_metadata() -> PrMetadata {
        PrMetadata {
            number: None,
            title: "commit subject".to_string(),
            authors: vec!["@author".to_string()],
            commit_hash: "abc1234def5678".to_string(),
            is_cherry_pick: false,
            cherry_picked_from: None,
        }
    }

    fn make_rollup() -> ChangelogRollup {
        ChangelogRollup::new_with_repo(Path::new("/tmp"), "test-org/test-repo")
    }

    #[test]
    fn test_format_entry_simple() {
        let rollup = make_rollup();
        let entry = make_entry("add new feature", "", ChangeType::Feature, false, None);
        insta::assert_snapshot!(rollup.format_entry(&entry), @r"
#### add new feature
");
    }

    #[test]
    fn test_format_entry_with_pr() {
        let rollup = make_rollup();
        let entry = make_entry(
            "add new feature",
            "",
            ChangeType::Feature,
            false,
            Some(make_pr(123)),
        );
        insta::assert_snapshot!(rollup.format_entry(&entry), @"#### add new feature ([#123](https://github.com/test-org/test-repo/pull/123)) by @author");
    }

    #[test]
    fn test_format_entry_commit_hash_fallback() {
        let rollup = make_rollup();
        let entry = make_entry(
            "add new feature",
            "",
            ChangeType::Feature,
            false,
            Some(make_commit_only_metadata()),
        );
        insta::assert_snapshot!(rollup.format_entry(&entry), @"#### add new feature ([abc1234](https://github.com/test-org/test-repo/commit/abc1234def5678)) by @author");
    }

    #[test]
    fn test_format_entry_with_body() {
        let rollup = make_rollup();
        let entry = make_entry(
            "add connection pooling",
            "Connections are now pooled and reused.",
            ChangeType::Feature,
            false,
            None,
        );
        insta::assert_snapshot!(rollup.format_entry(&entry), @r"
        #### add connection pooling

        Connections are now pooled and reused.
        ");
    }

    #[test]
    fn test_format_entry_with_multiline_body() {
        let rollup = make_rollup();
        let entry = make_entry(
            "add connection pooling",
            "Connections are now pooled and reused.\n\nThe pool size defaults to 10.",
            ChangeType::Feature,
            false,
            Some(make_pr(456)),
        );
        insta::assert_snapshot!(rollup.format_entry(&entry), @r###"
        #### add connection pooling ([#456](https://github.com/test-org/test-repo/pull/456)) by @author

        Connections are now pooled and reused.

        The pool size defaults to 10.
        "###);
    }

    #[test]
    fn test_format_entry_cherry_pick() {
        let rollup = make_rollup();
        let entry = make_entry(
            "fix critical bug",
            "",
            ChangeType::Fix,
            false,
            Some(PrMetadata {
                number: Some(789),
                title: "PR #789".to_string(),
                authors: vec!["author".to_string()],
                commit_hash: "def456".to_string(),
                is_cherry_pick: true,
                cherry_picked_from: Some(123),
            }),
        );
        insta::assert_snapshot!(rollup.format_entry(&entry), @r"
#### fix critical bug ([#789](https://github.com/test-org/test-repo/pull/789)) by author

*Cherry-picked from [#123](https://github.com/test-org/test-repo/pull/123)*
");
    }

    #[test]
    fn test_generate_version_changelog_single_feature() {
        let rollup = make_rollup();
        let entries = vec![make_entry(
            "add new feature",
            "",
            ChangeType::Feature,
            false,
            Some(make_pr(100)),
        )];
        insta::assert_snapshot!(rollup.generate_version_changelog(&entries, "1.0.0"), @r###"
        ## [1.0.0]

        ### ✨ Features

        #### add new feature ([#100](https://github.com/test-org/test-repo/pull/100)) by @author
        "###);
    }

    #[test]
    fn test_generate_version_changelog_multiple_types() {
        let rollup = make_rollup();
        let entries = vec![
            make_entry(
                "add feature A",
                "",
                ChangeType::Feature,
                false,
                Some(make_pr(101)),
            ),
            make_entry("fix bug B", "", ChangeType::Fix, false, Some(make_pr(102))),
            make_entry(
                "add feature C",
                "",
                ChangeType::Feature,
                false,
                Some(make_pr(103)),
            ),
        ];
        insta::assert_snapshot!(rollup.generate_version_changelog(&entries, "1.1.0"), @r###"
        ## [1.1.0]

        ### ✨ Features

        #### add feature A ([#101](https://github.com/test-org/test-repo/pull/101)) by @author

        #### add feature C ([#103](https://github.com/test-org/test-repo/pull/103)) by @author


        ### 🐛 Bug Fixes

        #### fix bug B ([#102](https://github.com/test-org/test-repo/pull/102)) by @author
        "###);
    }

    #[test]
    fn test_generate_version_changelog_with_breaking() {
        let rollup = make_rollup();
        let entries = vec![
            make_entry(
                "rename Config::new to Config::builder",
                "Migration: Replace `Config::new()` with `Config::builder().build()`.",
                ChangeType::Breaking,
                true,
                Some(make_pr(200)),
            ),
            make_entry(
                "add helper method",
                "",
                ChangeType::Feature,
                false,
                Some(make_pr(201)),
            ),
        ];
        insta::assert_snapshot!(rollup.generate_version_changelog(&entries, "2.0.0"), @r###"
        ## [2.0.0]

        ### 💥 Breaking Changes

        #### rename Config::new to Config::builder ([#200](https://github.com/test-org/test-repo/pull/200)) by @author

        Migration: Replace `Config::new()` with `Config::builder().build()`.


        ### ✨ Features

        #### add helper method ([#201](https://github.com/test-org/test-repo/pull/201)) by @author
        "###);
    }

    #[test]
    fn test_merge_entries_into_changelog_adds_new_entry() {
        let rollup = make_rollup();
        let existing = r"# Changelog

## [1.0.0]

### ✨ Features

- existing feature ([#100])

";
        let new_entries = vec![make_entry(
            "new feature",
            "",
            ChangeType::Feature,
            false,
            Some(make_pr(101)),
        )];
        let result = rollup
            .merge_entries_into_changelog(existing, &new_entries, "1.0.0")
            .unwrap();
        insta::assert_snapshot!(result, @r###"
        # Changelog

        ## [1.0.0]

        ### ✨ Features

        - existing feature ([#100])
        #### new feature ([#101](https://github.com/test-org/test-repo/pull/101)) by @author
        "###);
    }

    #[test]
    fn test_merge_entries_into_changelog_adds_new_section() {
        let rollup = make_rollup();
        let existing = r"# Changelog

## [1.0.0]

### ✨ Features

- existing feature ([#100])

";
        let new_entries = vec![make_entry(
            "fix a bug",
            "",
            ChangeType::Fix,
            false,
            Some(make_pr(101)),
        )];
        let result = rollup
            .merge_entries_into_changelog(existing, &new_entries, "1.0.0")
            .unwrap();
        insta::assert_snapshot!(result, @r###"
        # Changelog

        ## [1.0.0]

        ### ✨ Features

        - existing feature ([#100])

        ### 🐛 Bug Fixes

        #### fix a bug ([#101](https://github.com/test-org/test-repo/pull/101)) by @author
        "###);
    }

    #[test]
    fn test_merge_entries_into_changelog_skips_duplicates() {
        let rollup = make_rollup();
        let existing = r"# Changelog

## [1.0.0]

### ✨ Features

- existing feature ([#100])

";
        let new_entries = vec![make_entry(
            "existing feature",
            "",
            ChangeType::Feature,
            false,
            Some(make_pr(100)),
        )];
        let result = rollup
            .merge_entries_into_changelog(existing, &new_entries, "1.0.0")
            .unwrap();
        // Should not duplicate the entry
        assert_eq!(
            result.matches("existing feature").count(),
            1,
            "Entry should not be duplicated"
        );
    }

    #[test]
    fn test_merge_entries_preserves_other_versions() {
        let rollup = make_rollup();
        let existing = r"# Changelog

## [1.1.0]

### ✨ Features

- feature in 1.1 ([#200])

## [1.0.0]

### ✨ Features

- feature in 1.0 ([#100])

";
        let new_entries = vec![make_entry(
            "new feature",
            "",
            ChangeType::Feature,
            false,
            Some(make_pr(201)),
        )];
        let result = rollup
            .merge_entries_into_changelog(existing, &new_entries, "1.1.0")
            .unwrap();
        insta::assert_snapshot!(result, @r###"
        # Changelog

        ## [1.1.0]

        ### ✨ Features

        - feature in 1.1 ([#200])
        #### new feature ([#201](https://github.com/test-org/test-repo/pull/201)) by @author


        ## [1.0.0]

        ### ✨ Features

        - feature in 1.0 ([#100])
        "###);
    }

    #[test]
    fn test_parse_github_repo_from_ssh_url() {
        let url = "git@github.com:apollographql/apollo-platform-rs.git";
        assert_eq!(
            ChangelogRollup::parse_github_repo_from_url(url),
            Some("apollographql/apollo-platform-rs".to_string())
        );
    }

    #[test]
    fn test_parse_github_repo_from_https_url() {
        let url = "https://github.com/apollographql/apollo-platform-rs.git";
        assert_eq!(
            ChangelogRollup::parse_github_repo_from_url(url),
            Some("apollographql/apollo-platform-rs".to_string())
        );
    }

    #[test]
    fn test_parse_github_repo_from_https_url_no_git_suffix() {
        let url = "https://github.com/apollographql/apollo-platform-rs";
        assert_eq!(
            ChangelogRollup::parse_github_repo_from_url(url),
            Some("apollographql/apollo-platform-rs".to_string())
        );
    }

    #[test]
    fn test_merge_preserves_h4_entries_with_body() {
        let rollup = make_rollup();
        let existing = r#"# Changelog

## [1.0.0]

### 🔧 Other Changes

#### rename `error_metadata` to `error_metadata2` in public API ([#53](https://github.com/test-org/test-repo/pull/53)) by Bryn Cooke, GitHub, bryn

"#;
        let new_entries = vec![make_entry(
            "rename error_metadata2 to error_metadata",
            "Removes the `2` suffix from the registry function.",
            ChangeType::Other,
            false,
            Some(make_pr(73)),
        )];
        let result = rollup
            .merge_entries_into_changelog(existing, &new_entries, "1.0.0")
            .unwrap();
        insta::assert_snapshot!(result, @r###"
        # Changelog

        ## [1.0.0]

        ### 🔧 Other Changes

        #### rename `error_metadata` to `error_metadata2` in public API ([#53](https://github.com/test-org/test-repo/pull/53)) by Bryn Cooke, GitHub, bryn

        #### rename error_metadata2 to error_metadata ([#73](https://github.com/test-org/test-repo/pull/73)) by @author

        Removes the `2` suffix from the registry function.
        "###);
    }
}
