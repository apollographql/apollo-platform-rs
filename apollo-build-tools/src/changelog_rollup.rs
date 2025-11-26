//! File-based changelog rollup system
//!
//! This module handles collecting changelog entries from individual markdown files
//! in each crate's `changelogs/` directory and rolling them up into a single
//! CHANGELOG.md at release time.

use chrono::{DateTime, Utc};
use miette::{bail, IntoDiagnostic, Result};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

// Re-export ChangeType for backwards compatibility
pub use crate::core::commit_types::ChangeType;

/// Metadata about a PR that introduced a changelog entry
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct PrMetadata {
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
pub(crate) struct ChangelogEntry {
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

/// Collector for changelog entries from a crate's changelog directory
pub(crate) struct ChangelogCollector {
    workspace_root: PathBuf,
    /// Precompiled regex for conventional commit format
    conventional_regex: Regex,
    /// Precompiled regex for cherry-pick detection
    cherry_pick_regex: Regex,
    /// Precompiled regex for PR number extraction
    pr_number_regex: Regex,
    /// Precompiled regex for co-author extraction
    co_author_regex: Regex,
}

impl ChangelogCollector {
    pub fn new(workspace_root: &Path) -> Self {
        Self {
            workspace_root: workspace_root.to_path_buf(),
            conventional_regex: Regex::new(r"^(?:#{1,4}\s+)?([a-z]+)(!)?: ")
                .expect("Invalid conventional regex"),
            cherry_pick_regex: Regex::new(r"cherry picked from commit ([a-f0-9]+)")
                .expect("Invalid cherry-pick regex"),
            pr_number_regex: Regex::new(r"\(#(\d+)\)").expect("Invalid PR number regex"),
            co_author_regex: Regex::new(r"Co-authored-by:\s*([^<]+)")
                .expect("Invalid co-author regex"),
        }
    }

    /// Get the changelog directory for a crate
    ///
    /// `crate_path` can be either absolute or relative to workspace root
    pub fn changelog_dir(&self, crate_path: &Path) -> PathBuf {
        if crate_path.is_absolute() {
            crate_path.join("changelogs")
        } else {
            self.workspace_root.join(crate_path).join("changelogs")
        }
    }

    /// Collect all changelog entries for a crate
    ///
    /// `crate_path` can be either absolute or relative to workspace root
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

        if let Some(captures) = self.conventional_regex.captures(first_line) {
            let commit_type = captures.get(1).map(|m| m.as_str()).unwrap_or("other");
            let breaking = captures.get(2).is_some();
            return (ChangeType::from_commit(commit_type, breaking), breaking);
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
            if let Some(captures) = self.cherry_pick_regex.captures(line) {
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
            return Ok((pr_number, title));
        }

        // If no PR number found, use commit hash as fallback
        bail!(
            "Could not extract PR number from commit {}: {}",
            &commit_hash[..8.min(commit_hash.len())],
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
        for captures in self.co_author_regex.captures_iter(&body) {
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

        // Parse conventional commit (reuse the same regex pattern)
        if let Some(captures) = self.conventional_regex.captures(&subject) {
            let commit_type = captures.get(1).map(|m| m.as_str()).unwrap_or("other");
            let breaking = captures.get(2).is_some();
            return Ok((ChangeType::from_commit(commit_type, breaking), breaking));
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
pub(crate) struct ChangelogRollup {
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

    /// Smart merge changelog entries into an existing CHANGELOG.md
    ///
    /// This method is used when updating the final branch. It:
    /// 1. Parses the existing CHANGELOG.md to find the version section
    /// 2. Collects new entries from the changelogs/ directory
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
        let version_header = format!("## [{}]", version);

        // Find the start and end of the version section
        let version_start = existing
            .find(&version_header)
            .ok_or_else(|| miette::miette!("Version section not found"))?;

        // Find the next ## header (start of next version) or end of file
        let section_content_start = existing[version_start..]
            .find('\n')
            .map(|i| version_start + i + 1)
            .unwrap_or(existing.len());

        let next_version_start = existing[section_content_start..]
            .find("\n## ")
            .map(|i| section_content_start + i)
            .unwrap_or(existing.len());

        // Extract existing section content
        let existing_section = &existing[section_content_start..next_version_start];

        // Parse existing entries by section (### Features, ### Bug Fixes, etc.)
        let mut sections = self.parse_sections(existing_section);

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
            let section_title = format!("### {}", change_type.section_title());
            let section_entries = sections.entry(section_title.clone()).or_default();

            for entry in entries {
                let formatted = self.format_entry(entry);
                let entry_title = entry.content.lines().next().unwrap_or("");

                // Check if this entry already exists (by title)
                let exists = section_entries
                    .iter()
                    .any(|e| e.lines().next().unwrap_or("") == entry_title);

                if !exists {
                    section_entries.push(formatted);
                }
            }
        }

        // Rebuild the version section
        let mut new_section = String::new();
        new_section.push('\n');

        // Sort sections by change type order
        let mut section_order: Vec<_> = sections.keys().collect();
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
            if let Some(entries) = sections.get(section_title) {
                if !entries.is_empty() {
                    new_section.push_str(section_title);
                    new_section.push_str("\n\n");
                    for entry in entries {
                        new_section.push_str(entry);
                        new_section.push('\n');
                    }
                    new_section.push('\n');
                }
            }
        }

        // Reconstruct the full changelog
        let mut result = String::new();
        result.push_str(&existing[..section_content_start]);
        result.push_str(&new_section);
        result.push_str(&existing[next_version_start..]);

        Ok(result)
    }

    /// Parse a version section into its component sections
    fn parse_sections(&self, section: &str) -> HashMap<String, Vec<String>> {
        let mut sections: HashMap<String, Vec<String>> = HashMap::new();
        let mut current_section = String::new();
        let mut current_entries = Vec::new();
        let mut in_entry = false;
        let mut entry_lines = Vec::new();

        for line in section.lines() {
            if line.starts_with("### ") {
                // Save previous section
                if !current_section.is_empty() && !current_entries.is_empty() {
                    sections.insert(current_section.clone(), current_entries.clone());
                }
                current_section = line.to_string();
                current_entries = Vec::new();
                in_entry = false;
            } else if self.is_entry_start(line) {
                // Start of a new entry
                if in_entry && !entry_lines.is_empty() {
                    current_entries.push(entry_lines.join("\n"));
                }
                entry_lines = vec![line.to_string()];
                in_entry = true;
            } else if in_entry {
                // Continuation of current entry
                entry_lines.push(line.to_string());
            }
        }

        // Save final entry and section
        if in_entry && !entry_lines.is_empty() {
            current_entries.push(entry_lines.join("\n"));
        }
        if !current_section.is_empty() && !current_entries.is_empty() {
            sections.insert(current_section, current_entries);
        }

        sections
    }

    /// Check if a line starts a new changelog entry
    fn is_entry_start(&self, line: &str) -> bool {
        // Traditional markdown formats
        if line.starts_with("#### ") || line.starts_with("- ") {
            return true;
        }

        // Conventional commit format: type(scope): or type: at the start
        // Common types: feat, fix, refactor, docs, style, test, chore, perf, ci, build, revert
        let conventional_prefixes = [
            "feat:", "feat(",
            "fix:", "fix(",
            "refactor:", "refactor(",
            "docs:", "docs(",
            "style:", "style(",
            "test:", "test(",
            "chore:", "chore(",
            "perf:", "perf(",
            "ci:", "ci(",
            "build:", "build(",
            "revert:", "revert(",
        ];

        conventional_prefixes.iter().any(|prefix| line.starts_with(prefix))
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
        assert_eq!(ChangeType::from_commit("feat", false), ChangeType::Feature);
        assert_eq!(ChangeType::from_commit("fix", false), ChangeType::Fix);
        assert_eq!(ChangeType::from_commit("feat", true), ChangeType::Breaking);
        assert_eq!(
            ChangeType::from_commit("anything", true),
            ChangeType::Breaking
        );
    }
}
