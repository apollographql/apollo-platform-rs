//! Real implementation of semver checking using cargo-semver-checks

use crate::services::{GitOps, SemverCheckResult, SemverOps};
use crate::support::git;
use miette::{IntoDiagnostic, Result};
use std::path::PathBuf;
use std::process::Command;

/// Real implementation using cargo-semver-checks
pub(crate) struct RealSemverOps {
    workspace_root: PathBuf,
    git: Box<dyn GitOps>,
}

impl RealSemverOps {
    pub(crate) fn new(workspace_root: PathBuf, git: Box<dyn GitOps>) -> Self {
        Self {
            workspace_root,
            git,
        }
    }
}

impl SemverOps for RealSemverOps {
    fn check_crate(&self, crate_name: &str, base_ref: &str) -> Result<SemverCheckResult> {
        // Get latest tag to determine if crate has been released
        let latest_tag = git::get_latest_tag(&*self.git, crate_name)?;

        if latest_tag.is_none() {
            println!(
                "No release tags found for {} - skipping semver check",
                crate_name
            );
            return Ok(SemverCheckResult {
                is_released: false,
                latest_tag: None,
                has_breaking_changes: false,
                output: None,
            });
        }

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
            latest_tag,
            has_breaking_changes: has_breaking,
            output: Some(semver_output),
        })
    }
}
