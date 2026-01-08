//! CI output helpers for GitHub Actions
//!
//! All CI functionality is controlled by the `--ci` flag and `--summary-file` option,
//! which can be set via environment variables `CI` and `GITHUB_STEP_SUMMARY`.

use super::services::CiConfig;
use std::fs::OpenOptions;
use std::io::Write;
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
pub fn write_summary(markdown: &str) {
    if let Some(config) = CI_CONFIG.get()
        && let Some(ref summary_path) = config.summary_file
        && let Ok(mut file) = OpenOptions::new()
            .append(true)
            .create(true)
            .open(summary_path)
    {
        let _ = writeln!(file, "{}", markdown);
    }
}

/// Write a failure summary with details
pub fn write_failure_summary(title: &str, details: &str, help: Option<&str>) {
    let mut md = format!("## ❌ {}\n\n", title);
    md.push_str(details);

    if let Some(help_text) = help {
        md.push_str("\n\n### How to fix\n\n");
        md.push_str(help_text);
    }

    write_summary(&md);
}

/// Write a success summary
pub fn write_success_summary(title: &str, details: &str) {
    let md = format!("## ✅ {}\n\n{}", title, details);
    write_summary(&md);
}
