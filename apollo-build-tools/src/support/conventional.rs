//! Conventional commit parsing and validation

use regex::Regex;

/// Help text for conventional commit format
pub(crate) const CONVENTIONAL_COMMIT_HELP: &str = r#"
PR/commit title must follow conventional commit format:

  <type>[(<scope>)][!]: <description>

Types:
  feat     - A new feature for users
  fix      - A bug fix for users
  perf     - A performance improvement
  docs     - Documentation changes
  refactor - Code refactoring (no functional change)
  test     - Adding or updating tests
  chore    - Build/tooling changes
  ci       - CI/CD changes
  release  - Release-related commits (automated)
  merge    - Merge commits (automated)

Breaking changes:
  Add `!` after the type (before `:`) to indicate a breaking change.
  Example: feat!: remove deprecated API

Examples:
  feat(apollo-cache): add TTL support
  fix: prevent panic on empty input
  feat!: rename Config::new to Config::builder
  refactor(apollo-errors): simplify error handling
"#;

/// Parsed conventional commit
#[derive(Debug, Clone)]
pub(crate) struct ConventionalCommit {
    pub commit_type: String,
    pub scope: Option<String>,
    pub breaking: bool,
    pub description: String,
}

impl ConventionalCommit {
    /// Parse a title into conventional commit parts
    pub(crate) fn parse(title: &str) -> Option<Self> {
        let re =
            Regex::new(r"^(feat|fix|perf|docs|refactor|test|chore|ci|release|merge)(?:\(([^)]+)\))?(!)?: (.+)$")
                .unwrap();

        re.captures(title).map(|caps| ConventionalCommit {
            commit_type: caps.get(1).unwrap().as_str().to_string(),
            scope: caps.get(2).map(|m| m.as_str().to_string()),
            breaking: caps.get(3).is_some(),
            description: caps.get(4).unwrap().as_str().to_string(),
        })
    }

    /// Format back to a title string
    pub(crate) fn to_title(&self) -> String {
        let mut title = self.commit_type.clone();
        if let Some(ref scope) = self.scope {
            title.push_str(&format!("({})", scope));
        }
        if self.breaking {
            title.push('!');
        }
        title.push_str(": ");
        title.push_str(&self.description);
        title
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_simple() {
        let cc = ConventionalCommit::parse("feat: add new feature").unwrap();
        assert_eq!(cc.commit_type, "feat");
        assert_eq!(cc.scope, None);
        assert!(!cc.breaking);
        assert_eq!(cc.description, "add new feature");
    }

    #[test]
    fn test_parse_with_scope() {
        let cc = ConventionalCommit::parse("fix(apollo-cache): resolve memory leak").unwrap();
        assert_eq!(cc.commit_type, "fix");
        assert_eq!(cc.scope, Some("apollo-cache".to_string()));
        assert!(!cc.breaking);
        assert_eq!(cc.description, "resolve memory leak");
    }

    #[test]
    fn test_parse_breaking() {
        let cc = ConventionalCommit::parse("feat!: remove deprecated API").unwrap();
        assert_eq!(cc.commit_type, "feat");
        assert!(cc.breaking);
    }

    #[test]
    fn test_parse_breaking_with_scope() {
        let cc = ConventionalCommit::parse("feat(api)!: change return type").unwrap();
        assert_eq!(cc.commit_type, "feat");
        assert_eq!(cc.scope, Some("api".to_string()));
        assert!(cc.breaking);
    }

    #[test]
    fn test_roundtrip() {
        let original = "feat(apollo-cache)!: add breaking feature";
        let cc = ConventionalCommit::parse(original).unwrap();
        assert_eq!(cc.to_title(), original);
    }

    #[test]
    fn test_invalid() {
        assert!(ConventionalCommit::parse("invalid commit message").is_none());
        assert!(ConventionalCommit::parse("Added new feature").is_none());
        assert!(ConventionalCommit::parse("FEAT: uppercase type").is_none());
    }

    #[test]
    fn test_parse_release_with_scope() {
        let cc = ConventionalCommit::parse("release(apollo-errors): v0.1.0").unwrap();
        assert_eq!(cc.commit_type, "release");
        assert_eq!(cc.scope, Some("apollo-errors".to_string()));
        assert_eq!(cc.description, "v0.1.0");
    }

    #[test]
    fn test_parse_release_without_scope() {
        let cc = ConventionalCommit::parse("release: apollo-errors v0.1.0").unwrap();
        assert_eq!(cc.commit_type, "release");
        assert_eq!(cc.scope, None);
        assert_eq!(cc.description, "apollo-errors v0.1.0");
    }

    #[test]
    fn test_parse_merge_without_scope() {
        let cc = ConventionalCommit::parse(
            "merge: release/apollo-errors@0.1.0-final into release/apollo-errors@0.1.0",
        )
        .unwrap();
        assert_eq!(cc.commit_type, "merge");
        assert_eq!(cc.scope, None);
    }

    /// Verify that release and merge types are recognized as valid for scope-optional validation
    #[test]
    fn test_automated_types_no_scope_required() {
        // These types should parse successfully without scope
        for title in ["release: v0.1.0", "merge: branch-a into branch-b"] {
            let cc = ConventionalCommit::parse(title).expect(title);
            assert!(
                matches!(cc.commit_type.as_str(), "release" | "merge"),
                "Expected release or merge type for: {}",
                title
            );
            assert_eq!(cc.scope, None, "Expected no scope for: {}", title);
        }
    }
}
