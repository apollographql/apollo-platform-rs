//! Changeset file parsing using the markdown crate
//!
//! This module provides type-safe parsing and validation of changeset files
//! with YAML frontmatter using the markdown crate for proper markdown AST parsing.

use crate::support::changelog_markdown;
use markdown::{Constructs, ParseOptions, mdast::Node};
use miette::{Result, bail};
use serde::Deserialize;

/// Valid conventional commit types for changesets
pub(crate) const VALID_TYPES: &[&str] = &[
    "feat", "fix", "docs", "style", "refactor", "perf", "test", "build", "ci", "chore", "revert",
];

/// Parsed YAML frontmatter from a changeset file
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct ChangesetFrontmatter {
    /// Conventional commit type (e.g., "feat", "fix!", "refactor")
    #[serde(rename = "type")]
    pub type_: String,
    /// Short description of the change
    pub description: String,
    /// Related PR numbers (optional) - included in changelog entries
    #[serde(default)]
    pub related_prs: Vec<u32>,
}

/// A fully parsed changeset file
#[derive(Debug, Clone)]
pub(crate) struct Changeset {
    /// The parsed frontmatter
    pub frontmatter: ChangesetFrontmatter,
    /// The base type without `!` suffix (e.g., "feat" from "feat!")
    pub base_type: String,
    /// Whether this is a breaking change (type ends with `!`)
    pub breaking: bool,
    /// The markdown body content after the frontmatter (may be empty)
    pub body: String,
    /// The 1-based line of the file where the body starts
    pub body_line: usize,
}

/// Result of validating a changeset file
#[derive(Debug, Default)]
pub(crate) struct ChangesetValidation {
    /// Whether this is a breaking change
    pub breaking: bool,
    /// Validation errors (if any)
    pub errors: Vec<String>,
    /// The parsed changeset, when there are no errors
    pub changeset: Option<Changeset>,
}

/// Parse options for markdown with frontmatter enabled
fn parse_options() -> ParseOptions {
    ParseOptions {
        constructs: Constructs {
            frontmatter: true,
            ..Constructs::default()
        },
        ..ParseOptions::default()
    }
}

/// Parse a changeset file and extract its components
///
/// Returns a parsed `Changeset` if the file is valid, or an error describing
/// what went wrong.
pub(crate) fn parse(content: &str) -> Result<Changeset> {
    // Parse the markdown with frontmatter support
    let ast = markdown::to_mdast(content, &parse_options())
        .map_err(|e| miette::miette!("Failed to parse markdown: {}", e))?;

    // Extract the YAML frontmatter node
    let yaml_content = extract_yaml_from_ast(&ast)
        .ok_or_else(|| miette::miette!("Missing YAML frontmatter (file must start with `---`)"))?;

    // Parse the YAML frontmatter
    let frontmatter: ChangesetFrontmatter = serde_yaml::from_str(&yaml_content).map_err(|e| {
        if yaml_content.trim().is_empty() {
            miette::miette!("Empty frontmatter - `type` and `description` fields are required")
        } else if !yaml_content.contains("type:") {
            miette::miette!("Missing required field: `type`")
        } else if !yaml_content.contains("description:") {
            miette::miette!("Missing required field: `description`")
        } else {
            miette::miette!("YAML parse error: {}", e)
        }
    })?;

    // Parse the type field to extract base type and breaking flag
    let (base_type, breaking) = parse_type(&frontmatter.type_)?;

    // Validate the base type
    if !VALID_TYPES.contains(&base_type.as_str()) {
        bail!(
            "Invalid type: `{}` (valid types: {})",
            base_type,
            VALID_TYPES.join(", ")
        );
    }

    // Validate description is not empty
    if frontmatter.description.trim().is_empty() {
        bail!("Description cannot be empty");
    }

    let (body_line, body) = extract_body(&ast, content);

    Ok(Changeset {
        frontmatter,
        base_type,
        breaking,
        body: body.to_string(),
        body_line,
    })
}

/// Validate a changeset file and return detailed validation results
///
/// This is used for PR validation where we want to collect all errors
/// rather than failing on the first one.
pub(crate) fn validate(content: &str) -> ChangesetValidation {
    let mut errors = Vec::new();

    // Parse the markdown with frontmatter support
    let ast = match markdown::to_mdast(content, &parse_options()) {
        Ok(ast) => ast,
        Err(e) => {
            errors.push(format!("Failed to parse markdown: {}", e));
            return ChangesetValidation {
                errors,
                ..Default::default()
            };
        }
    };

    // Extract the YAML frontmatter node
    let yaml_content = match extract_yaml_from_ast(&ast) {
        Some(yaml) => yaml,
        None => {
            errors.push("Missing YAML frontmatter (file must start with `---`)".to_string());
            return ChangesetValidation {
                errors,
                ..Default::default()
            };
        }
    };

    // Parse the YAML frontmatter
    let frontmatter: ChangesetFrontmatter = match serde_yaml::from_str(&yaml_content) {
        Ok(fm) => fm,
        Err(e) => {
            if yaml_content.trim().is_empty() {
                errors.push(
                    "Empty frontmatter - `type` and `description` fields are required".to_string(),
                );
            } else if !yaml_content.contains("type:") {
                errors.push("Missing required field: `type`".to_string());
            } else if !yaml_content.contains("description:") {
                errors.push("Missing required field: `description`".to_string());
            } else {
                errors.push(format!("YAML parse error: {}", e));
            }
            return ChangesetValidation {
                errors,
                ..Default::default()
            };
        }
    };

    // Parse the type field
    let (base_type, breaking) = match parse_type(&frontmatter.type_) {
        Ok(result) => result,
        Err(e) => {
            errors.push(e.to_string());
            return ChangesetValidation {
                errors,
                ..Default::default()
            };
        }
    };

    // Validate the base type
    if !VALID_TYPES.contains(&base_type.as_str()) {
        errors.push(format!(
            "Invalid type: `{}` (valid types: {})",
            base_type,
            VALID_TYPES.join(", ")
        ));
    }

    // Validate description is not empty
    if frontmatter.description.trim().is_empty() {
        errors.push("Description cannot be empty".to_string());
    }

    let (body_line, body) = extract_body(&ast, content);
    let mut problems = changelog_markdown::check_headings(body);
    problems.extend(changelog_markdown::check_code_blocks(body));
    problems.sort_by_key(|problem| problem.line);
    errors.extend(
        problems
            .into_iter()
            .map(|problem| problem.offset_by(body_line - 1).to_string()),
    );

    let changeset = errors.is_empty().then(|| Changeset {
        frontmatter,
        base_type,
        breaking,
        body: body.to_string(),
        body_line,
    });
    ChangesetValidation {
        breaking,
        errors,
        changeset,
    }
}

/// Parse the type field to extract base type and breaking flag
fn parse_type(type_str: &str) -> Result<(String, bool)> {
    let type_str = type_str.trim();

    // Check for breaking change marker
    let breaking = type_str.ends_with('!');
    let base_type = type_str.trim_end_matches('!').to_string();

    // Validate format
    if base_type.is_empty() || !base_type.chars().all(|c| c.is_ascii_lowercase()) {
        bail!(
            "Invalid type format: `{}` (expected: type or type!, e.g., `feat` or `feat!`)",
            type_str
        );
    }

    Ok((base_type, breaking))
}

/// Extract YAML content from the AST
fn extract_yaml_from_ast(ast: &Node) -> Option<String> {
    if let Node::Root(root) = ast {
        for child in &root.children {
            if let Node::Yaml(yaml) = child {
                return Some(yaml.value.clone());
            }
        }
    }
    None
}

/// The text after the frontmatter, exactly as written apart from surrounding whitespace,
/// and the 1-based line of `content` where it starts
///
/// The body is copied rather than re-rendered from the AST so that any Markdown the
/// author wrote, such as code blocks nested in list items, reaches the changelog intact.
fn extract_body<'a>(ast: &Node, content: &'a str) -> (usize, &'a str) {
    let Node::Root(root) = ast else {
        return (1, "");
    };
    let Some(after_frontmatter) = root
        .children
        .iter()
        .find(|child| matches!(child, Node::Yaml(_)))
        .and_then(|frontmatter| frontmatter.position())
        .map(|position| position.end.offset)
    else {
        return (1, "");
    };
    let rest = &content[after_frontmatter..];
    let body_start = after_frontmatter + rest.len() - rest.trim_start().len();
    let body_line = content[..body_start].matches('\n').count() + 1;
    (body_line, rest.trim())
}

#[cfg(test)]
mod tests {
    use super::*;
    use indoc::{formatdoc, indoc};

    /// A changeset with `body` after four lines of frontmatter and a blank line, so body
    /// line N is file line N + 5
    fn changeset_with_body(body: &str) -> String {
        formatdoc! {"
            ---
            type: feat
            description: add feature
            ---

            {body}"
        }
    }

    /// The body that broke the changelog when list items were joined onto one line
    const LIST_ITEM_WITH_CODE_BLOCKS: &str = indoc! {"
        For application developers:
        - `InMemoryConfig::limit` is no longer optional. Use `InMemoryConfig::default()`.

          Before:

          ```rust
          let config = InMemoryConfig::<256> { limit: None };
          ```

          After:

          ```rust
          let config = InMemoryConfig::<256>::default();
          ```

        For end users:
        - The `limit` option no longer accepts `null`.
    "};

    #[test]
    fn test_validate_rejects_unclosed_code_fence() {
        let content = changeset_with_body(indoc! {"
            Use the new option:

            ```rust
            let x = 1;
        "});

        let result = validate(&content);

        assert_eq!(result.errors.len(), 1, "{:?}", result.errors);
        assert!(
            result.errors[0]
                .starts_with("Line 8: the code block opened with `` ``` `` is never closed"),
            "{:?}",
            result.errors
        );
    }

    #[test]
    fn test_validate_accepts_code_block_in_list_item() {
        let content = changeset_with_body(indoc! {"
            - Configure the client:

              ```yaml
              retries: 3
              ```
        "});

        let result = validate(&content);

        assert!(result.errors.is_empty(), "Errors: {:?}", result.errors);
    }

    #[test]
    fn test_validate_accepts_list_item_with_before_and_after_code_blocks() {
        let result = validate(&changeset_with_body(LIST_ITEM_WITH_CODE_BLOCKS));

        assert!(result.errors.is_empty(), "Errors: {:?}", result.errors);
    }

    #[test]
    fn test_validate_rejects_heading_in_list_item() {
        let content = changeset_with_body(indoc! {"
            - To migrate:

              ### Update the config
        "});

        let result = validate(&content);

        assert_eq!(result.errors.len(), 1, "{:?}", result.errors);
        assert!(
            result.errors[0].starts_with("Line 8: the heading `` ### Update the config ``"),
            "{:?}",
            result.errors
        );
        assert!(result.errors[0].contains("Use `#####` or **bold text** instead"));
    }

    #[test]
    fn test_validate_rejects_heading_in_quote() {
        let result = validate(&changeset_with_body("> ## Note\n>\n> Restart the service."));

        assert_eq!(result.errors.len(), 1, "{:?}", result.errors);
        assert!(
            result.errors[0].starts_with("Line 6: the heading `` ## Note ``"),
            "{:?}",
            result.errors
        );
    }

    #[test]
    fn test_validate_rejects_setext_heading() {
        let result = validate(&changeset_with_body(
            "Migration\n---------\n\nUpdate your code.",
        ));

        assert_eq!(result.errors.len(), 1, "{:?}", result.errors);
        assert!(
            result.errors[0].starts_with("Line 6: the heading `` Migration ``"),
            "{:?}",
            result.errors
        );
    }

    #[test]
    fn test_validate_accepts_level_five_and_six_headings() {
        let content = changeset_with_body(indoc! {"
            ##### Before

            ###### Details

            - To migrate:

              ##### After

              ###### Details
        "});

        let result = validate(&content);

        assert!(result.errors.is_empty(), "Errors: {:?}", result.errors);
        assert!(result.changeset.is_some());
    }

    #[test]
    fn test_validate_rejects_mermaid_block() {
        let content = changeset_with_body(indoc! {"
            How requests flow:

            ```mermaid
            flowchart LR
                Client --> Server
            ```
        "});

        let result = validate(&content);

        assert_eq!(result.errors.len(), 1, "{:?}", result.errors);
        assert!(
            result.errors[0].starts_with("Line 8: remove this Mermaid diagram"),
            "{:?}",
            result.errors
        );
    }

    #[test]
    fn test_validate_accepts_tables_lists_and_links() {
        let content = changeset_with_body(indoc! {"
            | Option | Default |
            |--------|---------|
            | `retries` | 3 |

            1. Update the dependency.
            2. Replace the removed options:
               - `retries` becomes `retry.attempts`
               - `backoff` becomes `retry.backoff`

            See the [migration guide](https://example.com/migrate) for details.
        "});

        let result = validate(&content);

        assert!(result.errors.is_empty(), "Errors: {:?}", result.errors);
    }

    #[test]
    fn test_parse_valid_changeset() {
        let content = r#"---
type: feat
description: add new feature
---

Some longer description.
"#;
        let result = parse(content).unwrap();
        assert_eq!(result.base_type, "feat");
        assert!(!result.breaking);
        assert_eq!(result.frontmatter.description, "add new feature");
        assert!(result.body.contains("Some longer description"));
    }

    #[test]
    fn test_parse_breaking_changeset() {
        let content = r#"---
type: feat!
description: breaking change
---
"#;
        let result = parse(content).unwrap();
        assert_eq!(result.base_type, "feat");
        assert!(result.breaking);
    }

    #[test]
    fn test_parse_with_related_prs() {
        let content = r#"---
type: fix
description: fix a bug
related_prs: [123, 456]
---
"#;
        let result = parse(content).unwrap();
        assert_eq!(result.frontmatter.related_prs, vec![123, 456]);
    }

    #[test]
    fn test_validate_missing_frontmatter() {
        let content = "Just some content without frontmatter";
        let result = validate(content);
        assert!(!result.errors.is_empty());
        assert!(result.errors[0].contains("Missing YAML frontmatter"));
    }

    #[test]
    fn test_validate_missing_type() {
        let content = r#"---
description: something
---
"#;
        let result = validate(content);
        assert!(!result.errors.is_empty());
        assert!(result.errors[0].contains("type"));
    }

    #[test]
    fn test_validate_missing_description() {
        let content = r#"---
type: feat
---
"#;
        let result = validate(content);
        assert!(!result.errors.is_empty());
        assert!(result.errors[0].contains("description"));
    }

    #[test]
    fn test_validate_invalid_type() {
        let content = r#"---
type: feature
description: something
---
"#;
        let result = validate(content);
        assert!(!result.errors.is_empty());
        assert!(result.errors[0].contains("Invalid type"));
    }

    #[test]
    fn test_validate_empty_description() {
        let content = r#"---
type: feat
description: ""
---
"#;
        let result = validate(content);
        assert!(!result.errors.is_empty());
        assert!(result.errors[0].contains("empty"));
    }

    #[test]
    fn test_parse_body_with_formatting() {
        let content = r#"---
type: feat
description: add feature
---

This is a **bold** and *italic* paragraph.

```rust
fn example() {}
```
"#;
        let result = parse(content).unwrap();
        assert!(result.body.contains("**bold**"));
        assert!(result.body.contains("*italic*"));
        assert!(result.body.contains("```rust"));
    }

    #[test]
    fn test_parse_body_keeps_code_blocks_nested_in_list_items() {
        let body = r#"The `limit` configuration is no longer nullable.

For application developers:
- `InMemoryConfig::limit` is no longer optional. To use its default value, use `InMemoryConfig::default()`.
  The default is taken from the `DEFAULT_LIMIT` type parameter.

  Before:

  ```rust
  let config = InMemoryConfig::<256> { limit: None };
  ```

  After:

  ```rust
  let config = InMemoryConfig::<256>::default();
  ```

For end users:
- The `limit` option in configuration no longer accepts `null`. To use the default value, omit the field entirely."#;
        let content = format!(
            r#"---
type: feat!
description: make limit non-optional
---

{body}
"#
        );

        let result = parse(&content).unwrap();
        assert_eq!(result.body, body);
    }

    #[test]
    fn test_parse_body_keeps_ordered_and_nested_lists() {
        let body = r#"To migrate:

1. Update the dependency.
2. Replace the removed options:
   - `retries` becomes `retry.attempts`
   - `backoff` becomes `retry.backoff`
3. Restart the service."#;
        let content = format!(
            r#"---
type: feat!
description: rename retry options
---

{body}

"#
        );

        let result = parse(&content).unwrap();
        assert_eq!(result.body, body);
    }

    #[test]
    fn test_validate_valid_changeset() {
        let content = r#"---
type: feat
description: add new feature
---

Some longer description.
"#;
        let result = validate(content);
        assert!(result.errors.is_empty(), "Errors: {:?}", result.errors);
        assert!(!result.breaking);
    }

    #[test]
    fn test_all_valid_types() {
        for type_name in VALID_TYPES {
            let content = format!(
                r#"---
type: {}
description: test
---
"#,
                type_name
            );
            let result = validate(&content);
            assert!(
                result.errors.is_empty(),
                "Type '{}' should be valid but got errors: {:?}",
                type_name,
                result.errors
            );
        }
    }

    #[test]
    fn test_validate_rejects_heading_in_body() {
        let content = r#"---
type: feat!
description: breaking change
---

Some description.

## Migration

If you rely on this, update your code.
"#;
        let result = validate(content);
        assert_eq!(result.errors.len(), 1, "{:?}", result.errors);
        assert!(
            result.errors[0].starts_with("Line 8: the heading `` ## Migration ``"),
            "Expected heading error, got: {:?}",
            result.errors
        );
        assert!(result.changeset.is_none());
    }

    #[test]
    fn test_validate_allows_bold_instead_of_heading() {
        let content = r#"---
type: feat!
description: breaking change
---

Some description.

**Migration**

If you rely on this, update your code.
"#;
        let result = validate(content);
        assert!(result.errors.is_empty(), "Errors: {:?}", result.errors);
    }
}
