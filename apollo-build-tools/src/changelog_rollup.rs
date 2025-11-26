//! File-based changelog rollup system
//!
//! This module handles collecting changelog entries from individual markdown files
//! in each crate's `changelogs/` directory and rolling them up into a single
//! CHANGELOG.md at release time.

use chrono::{DateTime, Utc};
use miette::{bail, IntoDiagnostic, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Metadata about a PR that introduced a changelog entry
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrMetadata {
    /// PR number
    pub number: u32,
    /// PR title
    pub title: String,
    /// Authors who contributed to the PR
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
pub struct ChangelogEntry {
    /// Path to the original markdown file
    pub file_path: PathBuf,
    /// The markdown content of the entry
    pub content: String,
    /// Whether this is a breaking change (determined from conventional commit)
    pub breaking: bool,
    /// The change type (feat, fix, etc.) from conventional commit
    pub change_type: ChangeType,
    /// PR metadata (None for uncommitted files)
    pub pr: Option<PrMetadata>,
    /// When the file was added
    pub added_at: DateTime<Utc>,
}

/// Type of change, derived from conventional commit of the PR
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ChangeType {
    Breaking,
    Feature,
    Fix,
    Performance,
    Documentation,
    Other,
}

impl ChangeType {
    pub fn from_conventional_type(commit_type: &str, breaking: bool) -> Self {
        if breaking {
            return ChangeType::Breaking;
        }
        match commit_type {
            "feat" => ChangeType::Feature,
            "fix" => ChangeType::Fix,
            "perf" => ChangeType::Performance,
            "docs" => ChangeType::Documentation,
            _ => ChangeType::Other,
        }
    }

    pub fn section_title(&self) -> &'static str {
        match self {
            ChangeType::Breaking => "💥 Breaking Changes",
            ChangeType::Feature => "✨ Features",
            ChangeType::Fix => "🐛 Bug Fixes",
            ChangeType::Performance => "⚡ Performance",
            ChangeType::Documentation => "📚 Documentation",
            ChangeType::Other => "🔧 Other Changes",
        }
    }

    pub fn order(&self) -> u8 {
        match self {
            ChangeType::Breaking => 0,
            ChangeType::Feature => 1,
            ChangeType::Fix => 2,
            ChangeType::Performance => 3,
            ChangeType::Documentation => 4,
            ChangeType::Other => 5,
        }
    }
}

/// Collector for changelog entries from a crate's changelog directory
pub struct ChangelogCollector {
    workspace_root: PathBuf,
}

impl ChangelogCollector {
    pub fn new(workspace_root: &Path) -> Self {
        Self {
            workspace_root: workspace_root.to_path_buf(),
        }
    }

    /// Get the changelog directory for a crate
    pub fn changelog_dir(&self, crate_path: &Path) -> PathBuf {
        self.workspace_root.join(crate_path).join("changelogs")
    }

    /// Collect all changelog entries for a crate
    pub fn collect(&self, crate_path: &Path) -> Result<Vec<ChangelogEntry>> {
        let changelog_dir = self.changelog_dir(crate_path);

        if !changelog_dir.exists() {
            return Ok(Vec::new());
        }

        let mut entries = Vec::new();

        for entry in std::fs::read_dir(&changelog_dir).into_diagnostic()? {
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

        // Try to find the PR that added this file (may not exist for uncommitted files)
        let pr = self.find_pr_for_file(file_path).ok();

        // Get the change type - from PR commit if available, otherwise parse from content
        let (change_type, breaking) = if let Some(ref pr) = pr {
            self.get_change_type_from_pr(pr)?
        } else {
            self.parse_change_type_from_content(&content)
        };

        // Get when the file was added (falls back to now for uncommitted files)
        let added_at = self
            .get_file_added_date(file_path)
            .unwrap_or_else(|_| Utc::now());

        Ok(ChangelogEntry {
            file_path: file_path.to_path_buf(),
            content: content.trim().to_string(),
            breaking,
            change_type,
            pr,
            added_at,
        })
    }

    /// Parse change type from the content's first line (conventional commit format)
    /// Supports both "#### type!: description" (heading) and "type!: description" (legacy) formats
    pub fn parse_change_type_from_content(&self, content: &str) -> (ChangeType, bool) {
        let first_line = content.lines().next().unwrap_or("");

        // Parse conventional commit format, optionally with #### prefix:
        // "#### type!: description" or "type!: description"
        let re = regex::Regex::new(r"^(?:#{1,4}\s+)?([a-z]+)(!)?: ").unwrap();
        if let Some(captures) = re.captures(first_line) {
            let commit_type = captures.get(1).map(|m| m.as_str()).unwrap_or("other");
            let breaking = captures.get(2).is_some();
            return (
                ChangeType::from_conventional_type(commit_type, breaking),
                breaking,
            );
        }

        (ChangeType::Other, false)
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

        // Check if this commit is a cherry-pick
        let (is_cherry_pick, original_commit) = self.check_cherry_pick(&commit_hash)?;

        // Get PR info from the commit (or original commit if cherry-picked)
        let pr_commit = if is_cherry_pick {
            original_commit.as_ref().unwrap_or(&commit_hash)
        } else {
            &commit_hash
        };

        let (pr_number, pr_title) = self.extract_pr_from_commit(pr_commit)?;
        let authors = self.get_commit_authors(&commit_hash)?;

        let cherry_picked_from = if is_cherry_pick {
            // Try to get PR from original commit
            self.extract_pr_from_commit(original_commit.as_ref().unwrap_or(&commit_hash))
                .ok()
                .map(|(num, _)| num)
        } else {
            None
        };

        Ok(PrMetadata {
            number: pr_number,
            title: pr_title,
            authors,
            commit_hash,
            is_cherry_pick,
            cherry_picked_from,
        })
    }

    /// Check if a commit is a cherry-pick and find the original commit
    fn check_cherry_pick(&self, commit_hash: &str) -> Result<(bool, Option<String>)> {
        // Check commit message for cherry-pick notation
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
            let re = regex::Regex::new(r"cherry picked from commit ([a-f0-9]+)").unwrap();
            if let Some(captures) = re.captures(line) {
                let original_hash = captures.get(1).map(|m| m.as_str().to_string());
                return Ok((true, original_hash));
            }
        }

        Ok((false, None))
    }

    /// Extract PR number and title from a commit message
    fn extract_pr_from_commit(&self, commit_hash: &str) -> Result<(u32, String)> {
        let output = Command::new("git")
            .args(["log", "-1", "--format=%s", commit_hash])
            .current_dir(&self.workspace_root)
            .output()
            .into_diagnostic()?;

        let subject = String::from_utf8_lossy(&output.stdout).trim().to_string();

        // Try to extract PR number from subject line (e.g., "feat: something (#123)")
        let re = regex::Regex::new(r"\(#(\d+)\)").unwrap();
        if let Some(captures) = re.captures(&subject) {
            let pr_number: u32 = captures
                .get(1)
                .unwrap()
                .as_str()
                .parse()
                .into_diagnostic()?;

            // Remove PR number from title for cleaner output
            let title = re.replace(&subject, "").trim().to_string();
            return Ok((pr_number, title));
        }

        // If no PR number found, use commit hash as fallback
        bail!(
            "Could not extract PR number from commit {}: {}",
            &commit_hash[..8],
            subject
        );
    }

    /// Get all authors who contributed to a commit
    fn get_commit_authors(&self, commit_hash: &str) -> Result<Vec<String>> {
        let output = Command::new("git")
            .args(["log", "-1", "--format=%an%n%cn", commit_hash])
            .current_dir(&self.workspace_root)
            .output()
            .into_diagnostic()?;

        let stdout = String::from_utf8_lossy(&output.stdout);
        let mut authors: Vec<String> = stdout
            .lines()
            .filter(|l| !l.is_empty())
            .map(String::from)
            .collect();

        authors.dedup();

        // Also check for Co-authored-by
        let output = Command::new("git")
            .args(["log", "-1", "--format=%b", commit_hash])
            .current_dir(&self.workspace_root)
            .output()
            .into_diagnostic()?;

        let body = String::from_utf8_lossy(&output.stdout);
        let co_author_re = regex::Regex::new(r"Co-authored-by:\s*([^<]+)").unwrap();
        for captures in co_author_re.captures_iter(&body) {
            if let Some(name) = captures.get(1) {
                let author = name.as_str().trim().to_string();
                if !authors.contains(&author) {
                    authors.push(author);
                }
            }
        }

        Ok(authors)
    }

    /// Get the change type from the PR's conventional commit
    fn get_change_type_from_pr(&self, pr: &PrMetadata) -> Result<(ChangeType, bool)> {
        let output = Command::new("git")
            .args(["log", "-1", "--format=%s", &pr.commit_hash])
            .current_dir(&self.workspace_root)
            .output()
            .into_diagnostic()?;

        let subject = String::from_utf8_lossy(&output.stdout).trim().to_string();

        // Parse conventional commit
        let re = regex::Regex::new(r"^([a-z]+)(?:\([^)]+\))?(!)?: ").unwrap();
        if let Some(captures) = re.captures(&subject) {
            let commit_type = captures.get(1).map(|m| m.as_str()).unwrap_or("other");
            let breaking = captures.get(2).is_some();
            return Ok((
                ChangeType::from_conventional_type(commit_type, breaking),
                breaking,
            ));
        }

        // Also check body for BREAKING CHANGE
        let output = Command::new("git")
            .args(["log", "-1", "--format=%b", &pr.commit_hash])
            .current_dir(&self.workspace_root)
            .output()
            .into_diagnostic()?;

        let body = String::from_utf8_lossy(&output.stdout);
        let breaking = body.contains("BREAKING CHANGE:") || body.contains("BREAKING-CHANGE:");

        Ok((ChangeType::Other, breaking))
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

/// Generator for beautiful CHANGELOG.md files
pub struct ChangelogRollup {
    workspace_root: PathBuf,
    collector: ChangelogCollector,
}

impl ChangelogRollup {
    pub fn new(workspace_root: &Path) -> Self {
        Self {
            workspace_root: workspace_root.to_path_buf(),
            collector: ChangelogCollector::new(workspace_root),
        }
    }

    /// Generate a changelog section for a version
    pub fn generate_version_changelog(
        &self,
        entries: &[ChangelogEntry],
        version: &str,
        date: &DateTime<Utc>,
    ) -> String {
        let mut output = String::new();

        // Version header
        output.push_str(&format!(
            "## [{}] - {}\n\n",
            version,
            date.format("%Y-%m-%d")
        ));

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

    /// Format a single changelog entry
    fn format_entry(&self, entry: &ChangelogEntry) -> String {
        let mut output = String::new();

        // The entry content is markdown, starting with #### heading
        // We include it as-is since each entry is its own heading
        output.push_str(&entry.content);

        // Add PR reference and authors if available
        if let Some(ref pr) = entry.pr {
            let authors_str = pr
                .authors
                .iter()
                .map(|a| format!("@{}", a.replace(' ', "")))
                .collect::<Vec<_>>()
                .join(", ");

            output.push_str(&format!("\n\n([#{}]", pr.number));

            if pr.is_cherry_pick {
                if let Some(original) = pr.cherry_picked_from {
                    output.push_str(&format!(", cherry-picked from #{}", original));
                }
            }

            output.push_str(&format!(") — {}", authors_str));
        }

        output
    }

    /// Roll up changelog entries into CHANGELOG.md
    pub fn rollup(&self, crate_path: &Path, version: &str, dry_run: bool) -> Result<String> {
        let entries = self.collector.collect(crate_path)?;

        if entries.is_empty() {
            return Ok("No changelog entries found.".to_string());
        }

        let now = Utc::now();
        let new_section = self.generate_version_changelog(&entries, version, &now);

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

        let now = Utc::now();
        Ok(self.generate_version_changelog(&entries, version, &now))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_change_type_ordering() {
        assert!(ChangeType::Breaking.order() < ChangeType::Feature.order());
        assert!(ChangeType::Feature.order() < ChangeType::Fix.order());
        assert!(ChangeType::Fix.order() < ChangeType::Other.order());
    }

    #[test]
    fn test_change_type_from_conventional() {
        assert_eq!(
            ChangeType::from_conventional_type("feat", false),
            ChangeType::Feature
        );
        assert_eq!(
            ChangeType::from_conventional_type("fix", false),
            ChangeType::Fix
        );
        assert_eq!(
            ChangeType::from_conventional_type("feat", true),
            ChangeType::Breaking
        );
        assert_eq!(
            ChangeType::from_conventional_type("anything", true),
            ChangeType::Breaking
        );
    }
}
