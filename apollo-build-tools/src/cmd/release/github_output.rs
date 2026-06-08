//! Helpers for writing to the GitHub Actions GITHUB_OUTPUT file

use miette::{IntoDiagnostic, Result};
use std::io::Write;

/// Write a key=value pair to $GITHUB_OUTPUT.
///
/// Falls back to stdout when the variable is not set (local dev / tests).
pub(crate) fn write_github_output(key: &str, value: &str) -> Result<()> {
    if let Ok(path) = std::env::var("GITHUB_OUTPUT") {
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(&path)
            .into_diagnostic()?;
        writeln!(file, "{key}={value}").into_diagnostic()?;
    } else {
        println!("{key}={value}");
    }
    Ok(())
}
