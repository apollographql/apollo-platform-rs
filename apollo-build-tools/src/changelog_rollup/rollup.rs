//! Changelog rollup and generation

use super::collector::ChangelogCollector;
use super::entry::ChangelogEntry;
use super::splice;
use crate::services::{Context, FileOps};
use crate::support::changelog_markdown::{self, MarkdownProblem};
use crate::support::changeset::Changeset;
use crate::support::commit_types::ChangeType;
use crate::support::release_settings::github_repository;
use chrono::Utc;
use miette::Result;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Generator for beautiful CHANGELOG.md files
pub(crate) struct ChangelogRollup<'a> {
    workspace_root: PathBuf,
    collector: ChangelogCollector<'a>,
    /// GitHub repository in "owner/repo" format
    github_repo: String,
}

impl<'a> ChangelogRollup<'a> {
    /// Create a new ChangelogRollup from a Context
    ///
    /// # Errors
    ///
    /// When the repository its links point to can't be determined.
    pub(crate) fn new(ctx: &'a Context) -> Result<Self> {
        Ok(ChangelogRollup {
            workspace_root: ctx.workspace_root().to_path_buf(),
            collector: ChangelogCollector::with_context(ctx),
            github_repo: github_repository(ctx)?,
        })
    }

    /// Get the GitHub URL base for this repository
    fn github_url(&self) -> String {
        format!("https://github.com/{}", self.github_repo)
    }

    /// Generate a changelog section for a version
    pub(crate) fn generate_version_changelog(
        &self,
        entries: &[ChangelogEntry],
        version: &str,
    ) -> String {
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
    pub(crate) fn format_entry(&self, entry: &ChangelogEntry) -> String {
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

            if pr.is_cherry_pick
                && let Some(original) = pr.cherry_picked_from
            {
                output.push_str(&format!(
                    "\n*Cherry-picked from [#{}]({}/pull/{})*\n",
                    original, github_url, original
                ));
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

    /// Check that a changeset's body keeps its structure once rolled up into CHANGELOG.md
    ///
    /// Returns the first block that changes, located by its line in the changeset file.
    pub(crate) fn check_body(&self, changeset: Changeset) -> Option<MarkdownProblem> {
        let body = changeset.body.clone();
        if body.is_empty() {
            return None;
        }
        let lines_before_body = changeset.body_line - 1;
        let entry = ChangelogEntry::new(PathBuf::new(), changeset, None, Utc::now());
        // A second entry after this one shows whether the body leaks into the text that follows it
        let section = self.generate_version_changelog(&[entry.clone(), entry], "0.0.0");
        let body_start = section.find(&format!("\n\n{body}\n"))? + 2;
        changelog_markdown::check_in_context(&body, &section, body_start)
            .map(|problem| problem.offset_by(lines_before_body))
    }

    /// Roll up changelog entries into CHANGELOG.md
    pub(crate) fn rollup(
        &self,
        crate_path: &Path,
        version: &str,
        dry_run: bool,
        fs: &dyn FileOps,
    ) -> Result<String> {
        let entries = self.collector.collect(crate_path, fs)?;

        if entries.is_empty() {
            return Ok("No changelog entries found.".to_string());
        }

        let new_section = self.generate_version_changelog(&entries, version);

        // Read existing CHANGELOG.md
        let changelog_path = self.workspace_root.join(crate_path).join("CHANGELOG.md");
        let existing_content = if fs.exists(&changelog_path) {
            fs.read(&changelog_path)?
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
            fs.write(&changelog_path, &updated_content)?;
            println!("Updated: {}", changelog_path.display());

            // Delete processed changelog files
            for entry in &entries {
                fs.remove_file(&entry.file_path)?;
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
    pub(crate) fn preview(
        &self,
        crate_path: &Path,
        version: &str,
        fs: &dyn FileOps,
    ) -> Result<String> {
        let entries = self.collector.collect(crate_path, fs)?;

        if entries.is_empty() {
            return Ok("No changelog entries found.".to_string());
        }

        Ok(self.generate_version_changelog(&entries, version))
    }

    /// Add new changeset entries to an existing CHANGELOG.md
    ///
    /// Used when updating the prep branch. Entries are added to the version's section and
    /// every other part of the file, including manual edits, is left as it was. When the file
    /// or the version's section doesn't exist yet, this falls back to [`Self::rollup`].
    pub(crate) fn smart_merge(
        &self,
        crate_path: &Path,
        version: &str,
        fs: &dyn FileOps,
    ) -> Result<()> {
        let entries = self.collector.collect(crate_path, fs)?;

        if entries.is_empty() {
            return Ok(());
        }

        let changelog_path = self.workspace_root.join(crate_path).join("CHANGELOG.md");
        let merged_content = if fs.exists(&changelog_path) {
            self.merge_entries_into_changelog(&fs.read(&changelog_path)?, &entries, version)
        } else {
            None
        };
        let Some(merged_content) = merged_content else {
            return self.rollup(crate_path, version, false, fs).map(|_| ());
        };

        fs.write(&changelog_path, &merged_content)?;

        for entry in &entries {
            fs.remove_file(&entry.file_path)?;
        }

        Ok(())
    }

    /// Insert new entries into the version's section of an existing changelog
    ///
    /// Returns `None` when the changelog has no section for `version`.
    pub(crate) fn merge_entries_into_changelog(
        &self,
        existing: &str,
        new_entries: &[ChangelogEntry],
        version: &str,
    ) -> Option<String> {
        let formatted: Vec<_> = new_entries
            .iter()
            .map(|entry| (entry.change_type, self.format_entry(entry)))
            .collect();
        splice::insert_entries(existing, version, &formatted)
    }
}
