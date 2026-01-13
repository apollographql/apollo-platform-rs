use miette::{Result, bail};
use regex::Regex;
use serde::{Deserialize, Serialize};

// Re-export BumpLevel for backwards compatibility
use crate::services::Context;
pub(crate) use crate::support::commit_types::BumpLevel;
use crate::support::{ci, conventional};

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
    ///
    /// Returns `BumpLevel::None` for automated commits that shouldn't trigger releases:
    /// - `release` and `merge` type commits
    /// - `chore(reconcile)` commits (merge release back to main)
    pub(crate) fn bump_level(&self) -> BumpLevel {
        // Automated commit types don't trigger releases
        if matches!(self.commit_type.as_str(), "release" | "merge") {
            return BumpLevel::None;
        }

        // Reconciliation commits merge release changes back to main
        if self.commit_type == "chore" && self.scope.as_deref() == Some("reconcile") {
            return BumpLevel::None;
        }

        BumpLevel::from_commit(&self.commit_type, self.breaking)
    }

    /// Check if this commit affects a specific crate based on scope or file changes
    pub(crate) fn affects_crate(&self, crate_name: &str, crate_path: Option<&str>) -> bool {
        // First check scope
        if let Some(scope) = &self.scope
            && (scope == crate_name || scope.contains(crate_name))
        {
            return true;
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
    pub(crate) fn new() -> Self {
        // Pattern: type(scope)!: description
        // - type: lowercase word
        // - scope: optional, in parentheses
        // - !: optional breaking change indicator
        // - description: the rest of the first line
        let commit_regex = Regex::new(
            r"^(?P<type>[a-z]+)(?:\((?P<scope>[^)]+)\))?(?P<breaking>!)?:\s*(?P<description>.+)$",
        )
        .unwrap();

        let pr_regex = Regex::new(r"\(#(?P<pr>\d+)\)").unwrap();

        Self {
            commit_regex,
            pr_regex,
        }
    }

    /// Parse a commit message into a ConventionalCommit with file changes
    pub(crate) fn parse_with_files(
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

pub(crate) struct CommitValidator<'a> {
    ctx: &'a Context,
}

impl<'a> CommitValidator<'a> {
    pub(crate) fn with_context(ctx: &'a Context) -> Self {
        Self { ctx }
    }

    /// Validate all commits between base and HEAD
    pub(crate) fn validate_commits(&self, base: &str) -> Result<()> {
        let commits = self.ctx.git.log_commits(base)?;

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

            ci::error(
                &self.ctx.ci,
                &format!(
                    "Found {} commit(s) that don't follow conventional commit format",
                    invalid_commits.len()
                ),
            );
            ci::write_failure_summary(
                &self.ctx.ci,
                &*self.ctx.fs,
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

    #[test]
    fn test_bump_levels_automated_commits() {
        let parser = CommitParser::new();

        // Release commits don't trigger bumps
        let release = parser
            .parse_with_files("a", "release: v1.0.0", Vec::new())
            .unwrap();
        assert_eq!(release.bump_level(), BumpLevel::None);

        // Merge commits don't trigger bumps
        let merge = parser
            .parse_with_files("b", "merge: branch into main", Vec::new())
            .unwrap();
        assert_eq!(merge.bump_level(), BumpLevel::None);

        // Reconciliation commits don't trigger bumps
        let reconcile = parser
            .parse_with_files(
                "c",
                "chore(reconcile): apollo-errors v1.0.0 release",
                Vec::new(),
            )
            .unwrap();
        assert_eq!(reconcile.bump_level(), BumpLevel::None);

        // But regular chore commits still trigger patch
        let chore = parser
            .parse_with_files("d", "chore: update deps", Vec::new())
            .unwrap();
        assert_eq!(chore.bump_level(), BumpLevel::Patch);
    }

    #[test]
    fn test_parse_invalid_commit_format() {
        let parser = CommitParser::new();
        let result = parser.parse_with_files("abc123", "This is not conventional", Vec::new());
        assert!(result.is_err());
    }

    #[test]
    fn test_parse_empty_message() {
        let parser = CommitParser::new();
        let result = parser.parse_with_files("abc123", "", Vec::new());
        assert!(result.is_err());
    }

    #[test]
    fn test_parse_breaking_change_in_body() {
        let parser = CommitParser::new();
        let message = "feat: add new api\n\nSome details\n\nBREAKING CHANGE: removes old api";
        let commit = parser
            .parse_with_files("abc123", message, Vec::new())
            .unwrap();

        assert!(commit.breaking);
        assert!(commit.body.is_some());
    }

    #[test]
    fn test_parse_breaking_change_hyphen_in_body() {
        let parser = CommitParser::new();
        let message = "feat: update api\n\nInfo\n\nBREAKING-CHANGE: old method removed";
        let commit = parser
            .parse_with_files("abc123", message, Vec::new())
            .unwrap();

        assert!(commit.breaking);
    }

    #[test]
    fn test_affects_crate_by_scope() {
        let parser = CommitParser::new();
        let commit = parser
            .parse_with_files("abc", "feat(apollo-cache): add feature", Vec::new())
            .unwrap();

        assert!(commit.affects_crate("apollo-cache", None));
        assert!(!commit.affects_crate("other-crate", None));
    }

    #[test]
    fn test_affects_crate_by_file_path() {
        let parser = CommitParser::new();
        let commit = parser
            .parse_with_files(
                "abc",
                "feat: add feature",
                vec!["apollo-cache/src/lib.rs".to_string()],
            )
            .unwrap();

        assert!(commit.affects_crate("apollo-cache", Some("apollo-cache")));
        assert!(!commit.affects_crate("other-crate", Some("other-crate")));
    }

    #[test]
    fn test_affects_crate_no_scope_no_files() {
        let parser = CommitParser::new();
        let commit = parser
            .parse_with_files("abc", "feat: add feature", Vec::new())
            .unwrap();

        // No scope and no files means it affects all crates
        assert!(commit.affects_crate("any-crate", None));
    }

    #[test]
    fn test_affects_crate_file_contains_name() {
        let parser = CommitParser::new();
        let commit = parser
            .parse_with_files(
                "abc",
                "feat: change",
                vec!["path/to/apollo-errors/file.rs".to_string()],
            )
            .unwrap();

        // Without crate_path, falls back to checking if file contains crate name
        assert!(commit.affects_crate("apollo-errors", None));
    }

    #[test]
    fn test_parser_default() {
        let parser = CommitParser::default();
        let commit = parser
            .parse_with_files("abc123", "fix: something", Vec::new())
            .unwrap();
        assert_eq!(commit.commit_type, "fix");
    }

    #[test]
    fn test_commit_types() {
        let parser = CommitParser::new();

        // Test various commit types
        let types = [
            "feat", "fix", "docs", "style", "refactor", "perf", "test", "chore",
        ];
        for t in types {
            let msg = format!("{}: some description", t);
            let commit = parser.parse_with_files("abc", &msg, Vec::new()).unwrap();
            assert_eq!(commit.commit_type, t);
        }
    }

    #[test]
    fn test_body_extraction() {
        let parser = CommitParser::new();
        let message = "feat: title\n\nThis is the body\nWith multiple lines";
        let commit = parser.parse_with_files("abc", message, Vec::new()).unwrap();

        assert_eq!(
            commit.body,
            Some("This is the body\nWith multiple lines".to_string())
        );
    }

    #[test]
    fn test_no_body() {
        let parser = CommitParser::new();
        let commit = parser
            .parse_with_files("abc", "feat: just a title", Vec::new())
            .unwrap();

        assert_eq!(commit.body, None);
    }
}
