//! CI output helpers for GitHub Actions
//!
//! All CI functionality is controlled by the `--ci` flag and `--summary-file` option,
//! which can be set via environment variables `CI` and `GITHUB_STEP_SUMMARY`.

use crate::services::{CiConfig, FileOps};

/// Output an error annotation that appears on the PR
pub(crate) fn error(ci: &CiConfig, message: &str) {
    if ci.enabled {
        // Escape newlines for the annotation
        let escaped = message.replace('\n', "%0A");
        println!("::error::{}", escaped);
    }
}

/// Output a warning annotation
pub(crate) fn warning(ci: &CiConfig, message: &str) {
    if ci.enabled {
        let escaped = message.replace('\n', "%0A");
        println!("::warning::{}", escaped);
    }
}

/// Write to the GitHub Actions job summary
pub(crate) fn write_summary(ci: &CiConfig, fs: &dyn FileOps, markdown: &str) {
    if let Some(ref summary_path) = ci.summary_file {
        let _ = fs.append(summary_path, markdown);
    }
}

/// Write a failure summary with details
pub(crate) fn write_failure_summary(
    ci: &CiConfig,
    fs: &dyn FileOps,
    title: &str,
    details: &str,
    help: Option<&str>,
) {
    let md = format_failure_summary(title, details, help);
    write_summary(ci, fs, &md);
}

/// Format a failure summary (testable without filesystem)
pub(crate) fn format_failure_summary(title: &str, details: &str, help: Option<&str>) -> String {
    let mut md = format!("## ❌ {}\n\n", title);
    md.push_str(details);

    if let Some(help_text) = help {
        md.push_str("\n\n### How to fix\n\n");
        md.push_str(help_text);
    }

    md
}

/// Write a success summary
pub(crate) fn write_success_summary(ci: &CiConfig, fs: &dyn FileOps, title: &str, details: &str) {
    let md = format_success_summary(title, details);
    write_summary(ci, fs, &md);
}

/// Format a success summary (testable without filesystem)
pub(crate) fn format_success_summary(title: &str, details: &str) -> String {
    format!("## ✅ {}\n\n{}", title, details)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::FakeFileOps;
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
        let ci = CiConfig {
            enabled: true,
            summary_file: Some(PathBuf::from("/tmp/summary.md")),
            github_output_file: None,
        };

        let fs = FakeFileOps::new();
        write_summary(&ci, &fs, "## Test\n\nContent");

        let content = fs.read(&PathBuf::from("/tmp/summary.md")).unwrap();
        assert!(content.contains("## Test"));
        assert!(content.contains("Content"));
    }

    #[test]
    fn test_write_summary_noop_when_no_summary_file() {
        let ci = CiConfig {
            enabled: true,
            summary_file: None,
            github_output_file: None,
        };

        let fs = FakeFileOps::new();
        write_summary(&ci, &fs, "## Test\n\nContent");

        // Should not create any file
        assert!(fs.read(&PathBuf::from("/tmp/summary.md")).is_err());
    }
}
