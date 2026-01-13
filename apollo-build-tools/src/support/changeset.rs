//! Changeset file parsing using the markdown crate
//!
//! This module provides type-safe parsing and validation of changeset files
//! with YAML frontmatter using the markdown crate for proper markdown AST parsing.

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
}

/// Result of validating a changeset file
#[derive(Debug)]
pub(crate) struct ChangesetValidation {
    /// Whether this is a breaking change
    pub breaking: bool,
    /// Validation errors (if any)
    pub errors: Vec<String>,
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

    // Extract the body content (everything after frontmatter)
    let body = extract_body_from_ast(&ast);

    Ok(Changeset {
        frontmatter,
        base_type,
        breaking,
        body,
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
                breaking: false,
                errors,
            };
        }
    };

    // Extract the YAML frontmatter node
    let yaml_content = match extract_yaml_from_ast(&ast) {
        Some(yaml) => yaml,
        None => {
            errors.push("Missing YAML frontmatter (file must start with `---`)".to_string());
            return ChangesetValidation {
                breaking: false,
                errors,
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
                breaking: false,
                errors,
            };
        }
    };

    // Parse the type field
    let (base_type, breaking) = match parse_type(&frontmatter.type_) {
        Ok(result) => result,
        Err(e) => {
            errors.push(e.to_string());
            return ChangesetValidation {
                breaking: false,
                errors,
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

    // Validate no headings in body (headings break changelog extraction)
    if let Some(heading) = find_heading_in_ast(&ast) {
        errors.push(format!(
            "Changeset body must not contain markdown headings. Found: `{}`\n\
             Headings in changesets break changelog extraction. Use **bold text** for emphasis instead.",
            heading
        ));
    }

    ChangesetValidation { breaking, errors }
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

/// Find any heading in the AST (headings can only exist in body, not frontmatter)
fn find_heading_in_ast(ast: &Node) -> Option<String> {
    if let Node::Root(root) = ast {
        for child in &root.children {
            if let Node::Heading(h) = child {
                let text: String = h
                    .children
                    .iter()
                    .filter_map(node_to_text)
                    .collect::<Vec<_>>()
                    .join("");
                let prefix = "#".repeat(h.depth as usize);
                return Some(format!("{} {}", prefix, text));
            }
        }
    }
    None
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

/// Extract body content from the AST (everything after frontmatter)
fn extract_body_from_ast(ast: &Node) -> String {
    let mut body_parts = Vec::new();

    if let Node::Root(root) = ast {
        let mut found_frontmatter = false;

        for child in &root.children {
            match child {
                Node::Yaml(_) => {
                    found_frontmatter = true;
                }
                _ if found_frontmatter => {
                    // Convert node back to approximate markdown representation
                    if let Some(text) = node_to_text(child) {
                        body_parts.push(text);
                    }
                }
                _ => {}
            }
        }
    }

    body_parts.join("\n\n").trim().to_string()
}

/// Convert an AST node back to approximate text representation
fn node_to_text(node: &Node) -> Option<String> {
    match node {
        Node::Paragraph(p) => {
            let text: String = p
                .children
                .iter()
                .filter_map(node_to_text)
                .collect::<Vec<_>>()
                .join("");
            Some(text)
        }
        Node::Text(t) => Some(t.value.clone()),
        Node::Strong(s) => {
            let inner: String = s
                .children
                .iter()
                .filter_map(node_to_text)
                .collect::<Vec<_>>()
                .join("");
            Some(format!("**{}**", inner))
        }
        Node::Emphasis(e) => {
            let inner: String = e
                .children
                .iter()
                .filter_map(node_to_text)
                .collect::<Vec<_>>()
                .join("");
            Some(format!("*{}*", inner))
        }
        Node::InlineCode(c) => Some(format!("`{}`", c.value)),
        Node::Code(c) => {
            let lang = c.lang.as_deref().unwrap_or("");
            Some(format!("```{}\n{}\n```", lang, c.value))
        }
        Node::Link(l) => {
            let text: String = l
                .children
                .iter()
                .filter_map(node_to_text)
                .collect::<Vec<_>>()
                .join("");
            Some(format!("[{}]({})", text, l.url))
        }
        Node::Heading(h) => {
            let text: String = h
                .children
                .iter()
                .filter_map(node_to_text)
                .collect::<Vec<_>>()
                .join("");
            let prefix = "#".repeat(h.depth as usize);
            Some(format!("{} {}", prefix, text))
        }
        Node::List(list) => {
            let items: Vec<String> = list
                .children
                .iter()
                .filter_map(|item| {
                    if let Node::ListItem(li) = item {
                        let text: String = li
                            .children
                            .iter()
                            .filter_map(node_to_text)
                            .collect::<Vec<_>>()
                            .join(" ");
                        Some(format!("- {}", text.trim()))
                    } else {
                        None
                    }
                })
                .collect();
            Some(items.join("\n"))
        }
        Node::Blockquote(bq) => {
            let text: String = bq
                .children
                .iter()
                .filter_map(node_to_text)
                .collect::<Vec<_>>()
                .join("\n");
            Some(
                text.lines()
                    .map(|l| format!("> {}", l))
                    .collect::<Vec<_>>()
                    .join("\n"),
            )
        }
        Node::ThematicBreak(_) => Some("---".to_string()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert!(!result.errors.is_empty());
        assert!(
            result.errors[0].contains("must not contain markdown headings"),
            "Expected heading error, got: {:?}",
            result.errors
        );
        assert!(result.errors[0].contains("## Migration"));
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
