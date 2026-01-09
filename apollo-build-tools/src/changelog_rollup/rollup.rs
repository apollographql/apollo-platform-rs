//! Changelog rollup and generation

use super::collector::ChangelogCollector;
use super::entry::ChangelogEntry;
use super::markdown::{extract_heading_text, extract_list_items, node_to_markdown};
use crate::core::commit_types::ChangeType;
use crate::core::services::FileOps;
use miette::{Result, bail};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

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
pub struct ChangelogRollup<'a> {
    workspace_root: PathBuf,
    collector: ChangelogCollector<'a>,
    /// GitHub repository in "owner/repo" format
    github_repo: String,
}

impl<'a> ChangelogRollup<'a> {
    /// Create a new ChangelogRollup
    ///
    /// If `github_repo` is provided, it will be used for PR links.
    /// Otherwise, falls back to detecting from git remote.
    pub fn new(workspace_root: &Path, github_repo: Option<&str>) -> ChangelogRollup<'static> {
        let github_repo = github_repo
            .map(String::from)
            .unwrap_or_else(|| Self::detect_github_repo(workspace_root));
        ChangelogRollup {
            workspace_root: workspace_root.to_path_buf(),
            collector: ChangelogCollector::new(workspace_root),
            github_repo,
        }
    }

    #[cfg(test)]
    pub fn new_with_repo(workspace_root: &Path, github_repo: &str) -> ChangelogRollup<'static> {
        ChangelogRollup {
            workspace_root: workspace_root.to_path_buf(),
            collector: ChangelogCollector::new(workspace_root),
            github_repo: github_repo.to_string(),
        }
    }

    /// Detect the GitHub repository from git remote
    fn detect_github_repo(workspace_root: &Path) -> String {
        // Parse from git remote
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
    pub fn parse_github_repo_from_url(url: &str) -> Option<String> {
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
    pub fn format_entry(&self, entry: &ChangelogEntry) -> String {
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

    /// Roll up changelog entries into CHANGELOG.md
    pub fn rollup(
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
    pub fn preview(&self, crate_path: &Path, version: &str, fs: &dyn FileOps) -> Result<String> {
        let entries = self.collector.collect(crate_path, fs)?;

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
    pub fn smart_merge(&self, crate_path: &Path, version: &str, fs: &dyn FileOps) -> Result<()> {
        let entries = self.collector.collect(crate_path, fs)?;

        if entries.is_empty() {
            return Ok(());
        }

        let changelog_path = self.workspace_root.join(crate_path).join("CHANGELOG.md");
        if !fs.exists(&changelog_path) {
            // No existing changelog, just do a regular rollup
            return self.rollup(crate_path, version, false, fs).map(|_| ());
        }

        let existing_content = fs.read(&changelog_path)?;

        // Parse existing changelog to extract version sections
        let version_header = format!("## [{}]", version);

        if !existing_content.contains(&version_header) {
            // Version section doesn't exist, do a regular rollup
            return self.rollup(crate_path, version, false, fs).map(|_| ());
        }

        // Find the version section and merge new entries
        let merged_content =
            self.merge_entries_into_changelog(&existing_content, &entries, version)?;

        // Write updated changelog
        fs.write(&changelog_path, &merged_content)?;

        // Delete processed changelog files
        for entry in &entries {
            fs.remove_file(&entry.file_path)?;
        }

        Ok(())
    }

    /// Merge new entries into an existing changelog, preserving existing content
    pub fn merge_entries_into_changelog(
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
            if let Some(entries) = parsed.sections.get(section_title)
                && !entries.is_empty()
            {
                result.push_str(&format!("### {}\n\n", section_title));
                for entry in entries {
                    result.push_str(entry);
                    result.push('\n');
                }
                result.push('\n');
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
