use crate::commits::{CommitValidator, ConventionalCommit};
use chrono::Utc;
use miette::Result;
use std::path::Path;

pub struct ChangelogGenerator {
    commit_validator: CommitValidator,
}

impl ChangelogGenerator {
    pub fn new(workspace_root: &Path) -> Result<Self> {
        let commit_validator = CommitValidator::new(workspace_root)?;
        Ok(Self { commit_validator })
    }

    /// Generate a changelog entry for a crate
    pub fn generate(&self, crate_name: &str, version: Option<&str>) -> Result<String> {
        let last_tag = self.commit_validator.get_last_tag(crate_name)?;
        let commits = self
            .commit_validator
            .get_crate_commits(crate_name, None, last_tag.as_deref())?;

        if commits.is_empty() {
            return Ok(String::new());
        }

        let version_str = version.unwrap_or("Unreleased");
        let date = Utc::now().format("%Y-%m-%d");

        let mut changelog = format!("## [{version_str}] - {date}\n\n");

        // Group commits by type
        let breaking: Vec<_> = commits.iter().filter(|c| c.breaking).collect();
        let features: Vec<_> = commits
            .iter()
            .filter(|c| c.commit_type == "feat" && !c.breaking)
            .collect();
        let fixes: Vec<_> = commits
            .iter()
            .filter(|c| c.commit_type == "fix" && !c.breaking)
            .collect();
        let perf: Vec<_> = commits
            .iter()
            .filter(|c| c.commit_type == "perf" && !c.breaking)
            .collect();
        let other: Vec<_> = commits
            .iter()
            .filter(|c| {
                !c.breaking
                    && c.commit_type != "feat"
                    && c.commit_type != "fix"
                    && c.commit_type != "perf"
                    && !["docs", "style", "test", "ci", "chore", "build"]
                        .contains(&c.commit_type.as_str())
            })
            .collect();

        // Breaking Changes section
        if !breaking.is_empty() {
            changelog.push_str("### Breaking Changes\n\n");
            for commit in breaking {
                changelog.push_str(&format_commit(commit));
            }
            changelog.push('\n');
        }

        // Features section
        if !features.is_empty() {
            changelog.push_str("### Features\n\n");
            for commit in features {
                changelog.push_str(&format_commit(commit));
            }
            changelog.push('\n');
        }

        // Bug Fixes section
        if !fixes.is_empty() {
            changelog.push_str("### Bug Fixes\n\n");
            for commit in fixes {
                changelog.push_str(&format_commit(commit));
            }
            changelog.push('\n');
        }

        // Performance section
        if !perf.is_empty() {
            changelog.push_str("### Performance\n\n");
            for commit in perf {
                changelog.push_str(&format_commit(commit));
            }
            changelog.push('\n');
        }

        // Other notable changes
        if !other.is_empty() {
            changelog.push_str("### Other Changes\n\n");
            for commit in other {
                changelog.push_str(&format_commit(commit));
            }
            changelog.push('\n');
        }

        Ok(changelog)
    }
}

fn format_commit(commit: &ConventionalCommit) -> String {
    let mut line = format!("- {}", commit.description);

    if let Some(pr) = commit.pr_number {
        // PR number is already in description, no need to add
        if !commit.description.contains(&format!("#{pr}")) {
            line.push_str(&format!(" (#{pr})"));
        }
    }

    line.push('\n');
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_commit() {
        let commit = ConventionalCommit {
            hash: "abc123".to_string(),
            commit_type: "feat".to_string(),
            scope: None,
            breaking: false,
            description: "add new feature".to_string(),
            body: None,
            pr_number: Some(123),
            changed_files: Vec::new(),
        };

        let formatted = format_commit(&commit);
        assert_eq!(formatted, "- add new feature (#123)\n");
    }

    #[test]
    fn test_format_commit_with_pr_in_description() {
        let commit = ConventionalCommit {
            hash: "abc123".to_string(),
            commit_type: "feat".to_string(),
            scope: None,
            breaking: false,
            description: "add new feature (#123)".to_string(),
            body: None,
            pr_number: Some(123),
            changed_files: Vec::new(),
        };

        let formatted = format_commit(&commit);
        // Should not duplicate the PR number
        assert_eq!(formatted, "- add new feature (#123)\n");
    }
}
