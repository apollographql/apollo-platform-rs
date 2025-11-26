//! CI output helpers for GitHub Actions

use std::env;
use std::fs::OpenOptions;
use std::io::Write;

/// Check if running in GitHub Actions
pub fn is_github_actions() -> bool {
    env::var("GITHUB_ACTIONS").is_ok()
}

/// Output an error annotation that appears on the PR
pub fn error(message: &str) {
    if is_github_actions() {
        // Escape newlines for the annotation
        let escaped = message.replace('\n', "%0A");
        println!("::error::{}", escaped);
    }
}

/// Output a warning annotation
pub fn warning(message: &str) {
    if is_github_actions() {
        let escaped = message.replace('\n', "%0A");
        println!("::warning::{}", escaped);
    }
}

/// Write to the GitHub Actions job summary
pub fn write_summary(markdown: &str) {
    if let Ok(summary_path) = env::var("GITHUB_STEP_SUMMARY") {
        if let Ok(mut file) = OpenOptions::new()
            .append(true)
            .create(true)
            .open(summary_path)
        {
            let _ = writeln!(file, "{}", markdown);
        }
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
