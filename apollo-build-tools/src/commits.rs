use miette::{bail, IntoDiagnostic, Result};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::process::Command;

// Re-export BumpLevel for backwards compatibility
pub use crate::core::commit_types::BumpLevel;
use crate::core::{ci, conventional};

/// A parsed conventional commit with full metadata
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct ConventionalCommit {
    pub hash: String,
    pub commit_type: String,
    pub scope: Option<String>,
    pub breaking: bool,
    pub description: String,
    pub body: Option<String>,
    pub pr_number: Option<u32>,
    /// Files changed in this commit
    #[serde(default)]
    pub changed_files: Vec<String>,
}

impl ConventionalCommit {
    /// Determine the semver bump level for this commit
    pub fn bump_level(&self) -> BumpLevel {
        BumpLevel::from_commit(&self.commit_type, self.breaking)
    }

    /// Check if this commit affects a specific crate based on scope or file changes
    pub fn affects_crate(&self, crate_name: &str, crate_path: Option<&str>) -> bool {
        // First check scope
        if let Some(scope) = &self.scope {
            if scope == crate_name || scope.contains(crate_name) {
                return true;
            }
        }

        // Then check file changes
        if !self.changed_files.is_empty() {
            if let Some(path) = crate_path {
                return self.changed_files.iter().any(|f| f.starts_with(path));
            }
            // If no crate path provided, check if any file contains the crate name
            return self.changed_files.iter().any(|f| f.contains(crate_name));
        }

        // No scope and no file info - assume it affects all crates
        self.scope.is_none()
    }
}

pub(crate) struct CommitParser {
    /// Regex for parsing conventional commit format
    commit_regex: Regex,
    /// Regex for extracting PR numbers
    pr_regex: Regex,
}

impl CommitParser {
    pub fn new() -> Self {
        // Pattern: type(scope)!: description
        // - type: lowercase word
        // - scope: optional, in parentheses
        // - !: optional breaking change indicator
        // - description: the rest of the first line
        let commit_regex = Regex::new(
            r"^(?P<type>[a-z]+)(?:\((?P<scope>[^)]+)\))?(?P<breaking>!)?:\s*(?P<description>.+)$",
        )
        .expect("Invalid commit regex");

        let pr_regex = Regex::new(r"\(#(?P<pr>\d+)\)").expect("Invalid PR regex");

        Self {
            commit_regex,
            pr_regex,
        }
    }

    /// Parse a commit message into a ConventionalCommit with file changes
    pub fn parse_with_files(
        &self,
        hash: &str,
        message: &str,
        changed_files: Vec<String>,
    ) -> Result<ConventionalCommit> {
        let lines: Vec<&str> = message.lines().collect();
        let first_line = lines
            .first()
            .ok_or_else(|| miette::miette!("Empty commit message"))?;

        let captures = self.commit_regex.captures(first_line).ok_or_else(|| {
            miette::miette!("Commit does not follow conventional format: {}", first_line)
        })?;

        let commit_type = captures.name("type").unwrap().as_str().to_string();
        let scope = captures.name("scope").map(|m| m.as_str().to_string());
        let breaking = captures.name("breaking").is_some();
        let description = captures.name("description").unwrap().as_str().to_string();

        // Extract PR number from description
        let pr_number = self
            .pr_regex
            .captures(&description)
            .and_then(|c| c.name("pr"))
            .and_then(|m| m.as_str().parse().ok());

        // Get body (everything after first line, skipping blank line)
        let body = if lines.len() > 2 {
            Some(lines[2..].join("\n"))
        } else {
            None
        };

        // Check for BREAKING CHANGE in body
        let breaking = breaking
            || body
                .as_ref()
                .map(|b| b.contains("BREAKING CHANGE:") || b.contains("BREAKING-CHANGE:"))
                .unwrap_or(false);

        Ok(ConventionalCommit {
            hash: hash.to_string(),
            commit_type,
            scope,
            breaking,
            description,
            body,
            pr_number,
            changed_files,
        })
    }
}

impl Default for CommitParser {
    fn default() -> Self {
        Self::new()
    }
}

pub(crate) struct CommitValidator {
    workspace_root: std::path::PathBuf,
    parser: CommitParser,
}

impl CommitValidator {
    pub fn new(workspace_root: &Path) -> Result<Self> {
        Ok(Self {
            workspace_root: workspace_root.to_path_buf(),
            parser: CommitParser::new(),
        })
    }

    /// Validate all commits between base and HEAD
    pub fn validate_commits(&self, base: &str) -> Result<()> {
        let commits = self.get_commits_since(base)?;

        let mut invalid_commits = Vec::new();

        for (hash, message) in &commits {
            let first_line = message.lines().next().unwrap_or("");

            // Skip merge commits (created by GitHub when PR branch is behind base)
            if first_line.starts_with("Merge ") {
                continue;
            }

            // Use the stricter conventional commit parser that validates types
            if conventional::ConventionalCommit::parse(first_line).is_none() {
                invalid_commits.push((hash.clone(), first_line.to_string()));
            }
        }

        if invalid_commits.is_empty() {
            Ok(())
        } else {
            // Build detailed error message
            let mut details =
                String::from("The following commits do not follow conventional commit format:\n\n");
            for (hash, title) in &invalid_commits {
                details.push_str(&format!("- `{}` - {}\n", &hash[..8.min(hash.len())], title));
            }

            ci::error(&format!(
                "Found {} commit(s) that don't follow conventional commit format",
                invalid_commits.len()
            ));
            ci::write_failure_summary(
                "Commit Message Validation Failed",
                &details,
                Some(conventional::CONVENTIONAL_COMMIT_HELP),
            );

            bail!(
                "{}\n{}",
                details.trim(),
                conventional::CONVENTIONAL_COMMIT_HELP
            );
        }
    }

    /// Get commits since a given ref
    pub fn get_commits_since(&self, base: &str) -> Result<Vec<(String, String)>> {
        let output = Command::new("git")
            .args([
                "log",
                "--format=%H%n%B%n---COMMIT_SEPARATOR---",
                &format!("{base}..HEAD"),
            ])
            .current_dir(&self.workspace_root)
            .output()
            .into_diagnostic()?;

        if !output.status.success() {
            bail!(
                "Failed to get git log: {}",
                String::from_utf8_lossy(&output.stderr)
            );
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        let mut commits = Vec::new();

        for commit_block in stdout.split("---COMMIT_SEPARATOR---") {
            let commit_block = commit_block.trim();
            if commit_block.is_empty() {
                continue;
            }

            let mut lines = commit_block.lines();
            if let Some(hash) = lines.next() {
                let message: String = lines.collect::<Vec<_>>().join("\n");
                if !message.is_empty() {
                    commits.push((hash.to_string(), message));
                }
            }
        }

        Ok(commits)
    }

    /// Get commits that affect a specific crate since its last tag
    pub fn get_crate_commits(
        &self,
        crate_name: &str,
        crate_path: Option<&str>,
        since_tag: Option<&str>,
    ) -> Result<Vec<ConventionalCommit>> {
        let base = since_tag.unwrap_or("HEAD~100"); // Default to last 100 commits if no tag

        // Get commits with file changes
        let mut output = Command::new("git")
            .args([
                "log",
                "--format=%H%n%B%n---FILES_START---",
                "--name-only",
                &format!("{base}..HEAD"),
            ])
            .current_dir(&self.workspace_root)
            .output()
            .into_diagnostic()?;

        if !output.status.success() {
            // If the base doesn't exist, try without range
            output = Command::new("git")
                .args([
                    "log",
                    "--format=%H%n%B%n---FILES_START---",
                    "--name-only",
                    "-100",
                ])
                .current_dir(&self.workspace_root)
                .output()
                .into_diagnostic()?;

            if !output.status.success() {
                bail!(
                    "Failed to get git log: {}",
                    String::from_utf8_lossy(&output.stderr)
                );
            }
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        let mut commits = Vec::new();

        // Split by commit (each commit starts with a hash on its own line)
        // Format: HASH\nMESSAGE\n---FILES_START---\nFILE1\nFILE2\n\nHASH\n...
        let commit_blocks: Vec<&str> = stdout.split("\n\n").collect();

        let mut i = 0;
        while i < commit_blocks.len() {
            let block = commit_blocks[i].trim();
            if block.is_empty() {
                i += 1;
                continue;
            }

            // Check if this block starts with a hash (40 hex chars)
            let first_line = block.lines().next().unwrap_or("");
            if first_line.len() >= 40 && first_line.chars().all(|c| c.is_ascii_hexdigit()) {
                let hash = first_line;

                // Parse the rest of the block
                let lines: Vec<&str> = block.lines().skip(1).collect();

                // Find where FILES_START marker is
                let files_start_idx = lines.iter().position(|l| *l == "---FILES_START---");

                let (message_lines, file_lines) = if let Some(idx) = files_start_idx {
                    let (msg, files) = lines.split_at(idx);
                    (
                        msg.to_vec(),
                        files.iter().skip(1).copied().collect::<Vec<_>>(),
                    )
                } else {
                    (lines.clone(), Vec::new())
                };

                let message = message_lines.join("\n").trim().to_string();

                // Collect file names (non-empty lines after FILES_START)
                let changed_files: Vec<String> = file_lines
                    .into_iter()
                    .filter(|l| !l.is_empty() && *l != "---FILES_START---")
                    .map(String::from)
                    .collect();

                if !message.is_empty() {
                    // Try to parse as conventional commit
                    if let Ok(commit) = self.parser.parse_with_files(hash, &message, changed_files)
                    {
                        // Check if commit affects this crate
                        if commit.affects_crate(crate_name, crate_path) {
                            commits.push(commit);
                        }
                    }
                }
            }

            i += 1;
        }

        Ok(commits)
    }

    /// Get the last tag for a crate
    pub fn get_last_tag(&self, crate_name: &str) -> Result<Option<String>> {
        let pattern = format!("{crate_name}-v*");

        let output = Command::new("git")
            .args(["tag", "-l", &pattern, "--sort=-v:refname"])
            .current_dir(&self.workspace_root)
            .output()
            .into_diagnostic()?;

        if !output.status.success() {
            return Ok(None);
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        Ok(stdout.lines().next().map(String::from))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_simple_commit() {
        let parser = CommitParser::new();
        let commit = parser
            .parse_with_files("abc123", "feat: add new feature", Vec::new())
            .unwrap();

        assert_eq!(commit.commit_type, "feat");
        assert_eq!(commit.scope, None);
        assert!(!commit.breaking);
        assert_eq!(commit.description, "add new feature");
    }

    #[test]
    fn test_parse_scoped_commit() {
        let parser = CommitParser::new();
        let commit = parser
            .parse_with_files("abc123", "fix(apollo-cache): fix memory leak", Vec::new())
            .unwrap();

        assert_eq!(commit.commit_type, "fix");
        assert_eq!(commit.scope, Some("apollo-cache".to_string()));
        assert!(!commit.breaking);
    }

    #[test]
    fn test_parse_breaking_commit() {
        let parser = CommitParser::new();
        let commit = parser
            .parse_with_files("abc123", "feat!: remove deprecated API", Vec::new())
            .unwrap();

        assert_eq!(commit.commit_type, "feat");
        assert!(commit.breaking);
    }

    #[test]
    fn test_parse_breaking_with_scope() {
        let parser = CommitParser::new();
        let commit = parser
            .parse_with_files(
                "abc123",
                "refactor(core)!: change trait signature",
                Vec::new(),
            )
            .unwrap();

        assert_eq!(commit.commit_type, "refactor");
        assert_eq!(commit.scope, Some("core".to_string()));
        assert!(commit.breaking);
    }

    #[test]
    fn test_parse_with_pr_number() {
        let parser = CommitParser::new();
        let commit = parser
            .parse_with_files("abc123", "feat: add caching support (#123)", Vec::new())
            .unwrap();

        assert_eq!(commit.pr_number, Some(123));
    }

    #[test]
    fn test_bump_levels() {
        let parser = CommitParser::new();

        let feat = parser
            .parse_with_files("a", "feat: new feature", Vec::new())
            .unwrap();
        assert_eq!(feat.bump_level(), BumpLevel::Minor);

        let fix = parser
            .parse_with_files("b", "fix: bug fix", Vec::new())
            .unwrap();
        assert_eq!(fix.bump_level(), BumpLevel::Patch);

        let breaking = parser
            .parse_with_files("c", "feat!: breaking change", Vec::new())
            .unwrap();
        assert_eq!(breaking.bump_level(), BumpLevel::Major);
    }
}
