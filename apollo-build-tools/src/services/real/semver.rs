//! Real implementation of semver checking using cargo-semver-checks

use crate::services::{SemverCheckResult, SemverOps};
use miette::{IntoDiagnostic, Result};
use std::path::PathBuf;
use std::process::Command;

/// Real implementation using cargo-semver-checks
pub(crate) struct RealSemverOps {
    workspace_root: PathBuf,
}

impl RealSemverOps {
    pub(crate) fn new(workspace_root: PathBuf) -> Self {
        Self { workspace_root }
    }
}

impl SemverOps for RealSemverOps {
    fn check_crate(&self, crate_name: &str, base_ref: &str) -> Result<SemverCheckResult> {
        println!("Running cargo-semver-checks against {}...", base_ref);

        let output = Command::new("cargo")
            .args([
                "semver-checks",
                "--package",
                crate_name,
                "--baseline-rev",
                base_ref,
            ])
            .current_dir(&self.workspace_root)
            .output()
            .into_diagnostic()?;

        let semver_output = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );

        let has_breaking = !output.status.success();

        if has_breaking {
            println!("  ⚠️  Breaking changes detected!");
        } else {
            println!("  ✓ No breaking changes");
        }

        Ok(SemverCheckResult {
            is_released: true,
            has_breaking_changes: has_breaking,
            output: Some(semver_output),
        })
    }
}
