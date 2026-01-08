//! CI output helpers for GitHub Actions
//!
//! All CI functionality is controlled by the `--ci` flag and `--summary-file` option,
//! which can be set via environment variables `CI` and `GITHUB_STEP_SUMMARY`.

use super::services::{CiConfig, FileOps};
use std::sync::OnceLock;

/// Global CI configuration set at startup
static CI_CONFIG: OnceLock<CiConfig> = OnceLock::new();

/// Initialize CI configuration (called from main)
pub fn init(config: CiConfig) {
    let _ = CI_CONFIG.set(config);
}

/// Check if CI mode is enabled
pub fn is_ci() -> bool {
    CI_CONFIG.get().is_some_and(|c| c.enabled)
}

/// Get the summary file path if configured
pub fn summary_file() -> Option<std::path::PathBuf> {
    CI_CONFIG.get().and_then(|c| c.summary_file.clone())
}

/// Output an error annotation that appears on the PR
pub fn error(message: &str) {
    if is_ci() {
        // Escape newlines for the annotation
        let escaped = message.replace('\n', "%0A");
        println!("::error::{}", escaped);
    }
}

/// Output a warning annotation
pub fn warning(message: &str) {
    if is_ci() {
        let escaped = message.replace('\n', "%0A");
        println!("::warning::{}", escaped);
    }
}

/// Write to the GitHub Actions job summary
pub fn write_summary(fs: &dyn FileOps, markdown: &str) {
    if let Some(ref summary_path) = summary_file() {
        let _ = fs.append(summary_path, markdown);
    }
}

/// Write a failure summary with details
pub fn write_failure_summary(fs: &dyn FileOps, title: &str, details: &str, help: Option<&str>) {
    let md = format_failure_summary(title, details, help);
    write_summary(fs, &md);
}

/// Format a failure summary (testable without filesystem)
pub fn format_failure_summary(title: &str, details: &str, help: Option<&str>) -> String {
    let mut md = format!("## ❌ {}\n\n", title);
    md.push_str(details);

    if let Some(help_text) = help {
        md.push_str("\n\n### How to fix\n\n");
        md.push_str(help_text);
    }

    md
}

/// Write a success summary
pub fn write_success_summary(fs: &dyn FileOps, title: &str, details: &str) {
    let md = format_success_summary(title, details);
    write_summary(fs, &md);
}

/// Format a success summary (testable without filesystem)
pub fn format_success_summary(title: &str, details: &str) -> String {
    format!("## ✅ {}\n\n{}", title, details)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::services::FakeFileOps;
    use std::path::PathBuf;

    #[test]
    fn test_format_success_summary() {
        let result = format_success_summary("Test Passed", "All checks completed");
        assert!(result.contains("## ✅ Test Passed"));
        assert!(result.contains("All checks completed"));
    }

    #[test]
    fn test_format_failure_summary_without_help() {
        let result = format_failure_summary("Test Failed", "Something went wrong", None);
        assert!(result.contains("## ❌ Test Failed"));
        assert!(result.contains("Something went wrong"));
        assert!(!result.contains("How to fix"));
    }

    #[test]
    fn test_format_failure_summary_with_help() {
        let result = format_failure_summary(
            "Test Failed",
            "Something went wrong",
            Some("Try running again"),
        );
        assert!(result.contains("## ❌ Test Failed"));
        assert!(result.contains("Something went wrong"));
        assert!(result.contains("### How to fix"));
        assert!(result.contains("Try running again"));
    }

    #[test]
    fn test_write_summary_appends_to_file() {
        // Initialize CI config with a summary file
        let _ = CI_CONFIG.set(CiConfig {
            enabled: true,
            summary_file: Some(PathBuf::from("/tmp/summary.md")),
        });

        let fs = FakeFileOps::new();
        write_summary(&fs, "## Test\n\nContent");

        let content = fs.read(&PathBuf::from("/tmp/summary.md")).unwrap();
        assert!(content.contains("## Test"));
        assert!(content.contains("Content"));
    }
}
