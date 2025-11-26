use miette::{bail, IntoDiagnostic, Result};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConventionalCommit {
    pub hash: String,
    pub commit_type: String,
    pub scope: Option<String>,
    pub breaking: bool,
    pub description: String,
    pub body: Option<String>,
    pub pr_number: Option<u32>,
}

impl ConventionalCommit {
    /// Determine the semver bump level for this commit
    pub fn bump_level(&self) -> BumpLevel {
        if self.breaking {
            BumpLevel::Major
        } else {
            match self.commit_type.as_str() {
                "feat" => BumpLevel::Minor,
                "fix" | "perf" | "refactor" | "docs" | "style" | "test" | "chore" | "build"
                | "ci" => BumpLevel::Patch,
                _ => BumpLevel::None,
            }
        }
    }

    /// Check if this commit affects a specific crate based on scope or file changes
    pub fn affects_crate(&self, crate_name: &str) -> bool {
        if let Some(scope) = &self.scope {
            scope == crate_name || scope.contains(crate_name)
        } else {
            // Without scope, we'd need to check file changes
            // For now, assume unscoped commits affect all crates
            true
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum BumpLevel {
    None,
    Patch,
    Minor,
    Major,
}

pub struct CommitParser {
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

    /// Parse a commit message into a ConventionalCommit
    pub fn parse(&self, hash: &str, message: &str) -> Result<ConventionalCommit> {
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
        })
    }

    /// Check if a message follows conventional commit format
    pub fn is_valid(&self, message: &str) -> bool {
        let first_line = message.lines().next().unwrap_or("");
        self.commit_regex.is_match(first_line)
    }
}

impl Default for CommitParser {
    fn default() -> Self {
        Self::new()
    }
}

pub struct CommitValidator {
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

        let mut errors = Vec::new();

        for (hash, message) in &commits {
            let first_line = message.lines().next().unwrap_or("");

            // Skip merge commits (created by GitHub when PR branch is behind base)
            if first_line.starts_with("Merge ") {
                continue;
            }

            if !self.parser.is_valid(message) {
                errors.push(format!(
                    "Commit {} does not follow conventional format:\n  {}",
                    &hash[..8],
                    first_line
                ));
            }
        }

        if errors.is_empty() {
            Ok(())
        } else {
            bail!(
                "Found {} invalid commit(s):\n\n{}",
                errors.len(),
                errors.join("\n\n")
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
        since_tag: Option<&str>,
    ) -> Result<Vec<ConventionalCommit>> {
        let base = since_tag.unwrap_or("HEAD~100"); // Default to last 100 commits if no tag

        // Get commits with file changes
        let output = Command::new("git")
            .args([
                "log",
                "--format=%H%n%B%n---COMMIT_SEPARATOR---",
                "--name-only",
                &format!("{base}..HEAD"),
            ])
            .current_dir(&self.workspace_root)
            .output()
            .into_diagnostic()?;

        if !output.status.success() {
            // If the base doesn't exist, try without range
            let output = Command::new("git")
                .args(["log", "--format=%H%n%B%n---COMMIT_SEPARATOR---", "-100"])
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

        for commit_block in stdout.split("---COMMIT_SEPARATOR---") {
            let commit_block = commit_block.trim();
            if commit_block.is_empty() {
                continue;
            }

            let mut lines = commit_block.lines();
            if let Some(hash) = lines.next() {
                let message: String = lines
                    .take_while(|l| !l.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n");

                if message.is_empty() {
                    continue;
                }

                // Try to parse as conventional commit
                if let Ok(commit) = self.parser.parse(hash, &message) {
                    // Check if commit affects this crate
                    if commit.affects_crate(crate_name) {
                        commits.push(commit);
                    }
                }
            }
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
        let commit = parser.parse("abc123", "feat: add new feature").unwrap();

        assert_eq!(commit.commit_type, "feat");
        assert_eq!(commit.scope, None);
        assert!(!commit.breaking);
        assert_eq!(commit.description, "add new feature");
    }

    #[test]
    fn test_parse_scoped_commit() {
        let parser = CommitParser::new();
        let commit = parser
            .parse("abc123", "fix(apollo-cache): fix memory leak")
            .unwrap();

        assert_eq!(commit.commit_type, "fix");
        assert_eq!(commit.scope, Some("apollo-cache".to_string()));
        assert!(!commit.breaking);
    }

    #[test]
    fn test_parse_breaking_commit() {
        let parser = CommitParser::new();
        let commit = parser
            .parse("abc123", "feat!: remove deprecated API")
            .unwrap();

        assert_eq!(commit.commit_type, "feat");
        assert!(commit.breaking);
    }

    #[test]
    fn test_parse_breaking_with_scope() {
        let parser = CommitParser::new();
        let commit = parser
            .parse("abc123", "refactor(core)!: change trait signature")
            .unwrap();

        assert_eq!(commit.commit_type, "refactor");
        assert_eq!(commit.scope, Some("core".to_string()));
        assert!(commit.breaking);
    }

    #[test]
    fn test_parse_with_pr_number() {
        let parser = CommitParser::new();
        let commit = parser
            .parse("abc123", "feat: add caching support (#123)")
            .unwrap();

        assert_eq!(commit.pr_number, Some(123));
    }

    #[test]
    fn test_bump_levels() {
        let parser = CommitParser::new();

        let feat = parser.parse("a", "feat: new feature").unwrap();
        assert_eq!(feat.bump_level(), BumpLevel::Minor);

        let fix = parser.parse("b", "fix: bug fix").unwrap();
        assert_eq!(fix.bump_level(), BumpLevel::Patch);

        let breaking = parser.parse("c", "feat!: breaking change").unwrap();
        assert_eq!(breaking.bump_level(), BumpLevel::Major);
    }
}
