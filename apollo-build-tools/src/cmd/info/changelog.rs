//! Extract a specific version's section from CHANGELOG.md

use crate::services::Context;
use crate::support::interactive::{self, Interactivity};
use crate::workspace::Workspace;
use clap::Args;
use miette::Result;

#[derive(Args)]
pub(crate) struct ChangelogCmd {
    /// Name of the crate
    #[arg(value_name = "CRATE")]
    pub crate_name: Option<String>,

    /// Version to extract (e.g., "0.1.0")
    #[arg(long, required = true)]
    pub version: String,
}

impl ChangelogCmd {
    pub(crate) fn run(&self, ctx: &Context) -> Result<()> {
        let workspace_root = ctx.workspace_root();
        let crate_name = match &self.crate_name {
            Some(name) => name.clone(),
            None => interactive::select_crate(
                Interactivity::detect(ctx, false),
                workspace_root,
                &*ctx.fs,
            )?,
        };

        // Get crate path
        let workspace = Workspace::load(workspace_root, &*ctx.fs)?;
        let crate_info = workspace
            .get_crate(&crate_name)
            .ok_or_else(|| miette::miette!("Crate '{}' not found in workspace", crate_name))?;

        let changelog_path = workspace_root.join(&crate_info.path).join("CHANGELOG.md");
        if !ctx.fs.exists(&changelog_path) {
            // No changelog, return empty
            return Ok(());
        }

        let content = ctx.fs.read(&changelog_path)?;

        let section = extract_version_section(&content, &self.version);
        if let Some(section) = section {
            print!("{}", section);
        }

        Ok(())
    }
}

/// Check if a line is a version header (## x.y.z or ## vx.y.z, not in brackets)
fn is_version_header(line: &str) -> bool {
    if !line.starts_with("## ") {
        return false;
    }
    let rest = line[3..].trim();
    // Check for version pattern: starts with digit or 'v' followed by digit
    if let Some(first) = rest.chars().next() {
        if first.is_ascii_digit() {
            return true;
        }
        if first == 'v'
            && let Some(second) = rest.chars().nth(1)
        {
            return second.is_ascii_digit();
        }
    }
    false
}

/// Extract the section for a specific version from changelog content
pub(crate) fn extract_version_section(content: &str, version: &str) -> Option<String> {
    find_version_section(content, version).map(|(_, section)| section)
}

/// The section for a specific version from changelog content, with the 1-based line of
/// `content` it starts on
pub(crate) fn find_version_section(content: &str, version: &str) -> Option<(usize, String)> {
    let mut start_line = 0;
    let mut in_section = false;
    let mut section_lines = Vec::new();

    // Look for ## [version] or ## version header
    let version_patterns = [
        format!("## [{}]", version),
        format!("## {}", version),
        format!("## v{}", version),
        format!("## [v{}]", version),
    ];

    for (index, line) in content.lines().enumerate() {
        if in_section {
            // Check if we hit the next version section (## [x.y.z] or ## x.y.z)
            // Don't stop at other ## headers like "## Migration"
            if line.starts_with("## [") || is_version_header(line) {
                break;
            }
            section_lines.push(line);
        } else {
            // Check if this line starts the version section we want
            for pattern in &version_patterns {
                if line.starts_with(pattern) {
                    in_section = true;
                    start_line = index + 1;
                    section_lines.push(line);
                    break;
                }
            }
        }
    }

    if section_lines.is_empty() {
        return None;
    }

    // Trim trailing empty lines
    while section_lines.last().map(|l| l.is_empty()).unwrap_or(false) {
        section_lines.pop();
    }

    Some((start_line, section_lines.join("\n")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_version_section() {
        let content = r#"# Changelog

## [0.2.0] - 2024-01-15

### Added
- New feature X

### Fixed
- Bug Y

## [0.1.0] - 2024-01-01

### Added
- Initial release
"#;

        let section = extract_version_section(content, "0.2.0").unwrap();
        assert!(section.contains("## [0.2.0]"));
        assert!(section.contains("New feature X"));
        assert!(section.contains("Bug Y"));
        assert!(!section.contains("## [0.1.0]"));
        assert!(!section.contains("Initial release"));
    }

    #[test]
    fn test_extract_nonexistent_version() {
        let content = r#"# Changelog

## [0.1.0]

### Added
- Initial
"#;

        let section = extract_version_section(content, "0.2.0");
        assert!(section.is_none());
    }

    #[test]
    fn test_extract_version_with_migration_subsection() {
        let content = r#"# Changelog

## [0.1.0]

### 💥 Breaking Changes

#### use snake_case field names

Extension field names now use snake_case.

## Migration

If you rely on field names, update your code.

#### remove apollo-errors-core crate

The crate was removed.

### ✨ Features

#### add JSON-RPC support

New feature added.

## [0.0.1]

### Added
- Initial release
"#;

        let section = extract_version_section(content, "0.1.0").unwrap();
        assert!(section.contains("## [0.1.0]"));
        assert!(section.contains("use snake_case field names"));
        assert!(section.contains("## Migration"));
        assert!(section.contains("remove apollo-errors-core crate"));
        assert!(section.contains("add JSON-RPC support"));
        assert!(!section.contains("## [0.0.1]"));
        assert!(!section.contains("Initial release"));
    }

    #[test]
    fn test_is_version_header() {
        assert!(is_version_header("## 0.1.0"));
        assert!(is_version_header("## v0.1.0"));
        assert!(is_version_header("## 1.2.3 - 2024-01-01"));
        assert!(!is_version_header("## [0.1.0]")); // Brackets handled separately
        assert!(!is_version_header("## Migration"));
        assert!(!is_version_header("## Added"));
        assert!(!is_version_header("### 0.1.0")); // Wrong heading level
    }
}
