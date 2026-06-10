//! Helpers for writing to the GitHub Actions GITHUB_OUTPUT file

use crate::services::{CiConfig, FileOps};
use miette::Result;

/// Write a key=value pair to $GITHUB_OUTPUT.
///
/// Falls back to stdout when no output file is configured (local dev / tests).
pub(crate) fn write_github_output(
    ci: &CiConfig,
    fs: &dyn FileOps,
    key: &str,
    value: &str,
) -> Result<()> {
    if let Some(ref path) = ci.github_output_file {
        fs.append(path, &format!("{key}={value}\n"))?;
    } else {
        println!("{key}={value}");
    }
    Ok(())
}
