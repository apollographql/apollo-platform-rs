//! Validate PR title

use crate::core::{ci, conventional, github, semver};
use clap::Args;
use miette::{bail, Result};
use std::path::Path;

#[derive(Args)]
pub struct TitleCmd {
    /// PR number to validate (uses current branch's PR if not specified)
    #[arg(value_name = "PR_NUMBER")]
    pub pr_number: Option<u32>,

    /// Path to the crate being changed (for semver checking)
    #[arg(long)]
    pub crate_path: Option<String>,
}

impl TitleCmd {
    pub fn run(&self, workspace_root: &Path) -> Result<()> {
        let pr_info = github::get_pr_info(workspace_root, self.pr_number)?;

        println!("Validating PR #{} title: {}", pr_info.number, pr_info.title);

        // Validate conventional commit format
        let parsed = match conventional::ConventionalCommit::parse(&pr_info.title) {
            Some(p) => {
                println!("  ✓ Title follows conventional commit format");
                p
            }
            None => {
                let error_msg = format!(
                    "PR title is not a valid conventional commit:\n  \"{}\"",
                    pr_info.title
                );

                ci::error(&error_msg);
                ci::write_failure_summary(
                    "PR Title Validation Failed",
                    &format!(
                        "The PR title `{}` does not follow conventional commit format.",
                        pr_info.title
                    ),
                    Some(conventional::CONVENTIONAL_COMMIT_HELP),
                );

                bail!("{}\n{}", error_msg, conventional::CONVENTIONAL_COMMIT_HELP);
            }
        };

        // Validate breaking flag against semver
        self.validate_breaking(workspace_root, &parsed, &pr_info)?;

        ci::write_success_summary(
            "PR Title Validation Passed",
            &format!(
                "- **Type:** `{}`\n- **Scope:** {}\n- **Breaking:** {}\n- **Description:** {}",
                parsed.commit_type,
                parsed.scope.as_deref().unwrap_or("_none_"),
                if parsed.breaking { "Yes" } else { "No" },
                parsed.description
            ),
        );

        println!("\n✅ PR title validation passed");
        Ok(())
    }

    fn validate_breaking(
        &self,
        workspace_root: &Path,
        parsed: &conventional::ConventionalCommit,
        pr_info: &github::PrInfo,
    ) -> Result<()> {
        // Skip validation for automated commit types that don't need scope
        if matches!(parsed.commit_type.as_str(), "release" | "merge") {
            return Ok(());
        }

        let base_ref = pr_info.base_ref();

        // Determine which crate to check:
        // 1. Explicit --crate-path argument
        // 2. Scope from PR title
        // 3. Auto-detect from changed files
        let crate_to_check = self
            .crate_path
            .as_ref()
            .and_then(|p| {
                Path::new(p)
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
            })
            .or_else(|| parsed.scope.clone())
            .or_else(|| {
                // Auto-detect from changed files
                let crates =
                    semver::detect_changed_crates(workspace_root, &base_ref).unwrap_or_default();

                if crates.len() == 1 {
                    let crate_name = crates.into_iter().next().expect("Length checked above");
                    println!("  Auto-detected crate from changed files: {}", crate_name);
                    Some(crate_name)
                } else {
                    None
                }
            });

        // Check for multiple crates changed without a scope
        if crate_to_check.is_none() {
            let changed_crates =
                semver::detect_changed_crates(workspace_root, &base_ref).unwrap_or_default();

            if changed_crates.len() > 1 {
                let error_msg = format!(
                    "Multiple crates changed ({}) but PR title has no scope.\nAdd a scope to indicate which crate this PR primarily affects: `{}(crate-name):`",
                    changed_crates.join(", "),
                    parsed.commit_type
                );

                ci::error(&error_msg);
                ci::write_failure_summary(
                    "Missing Scope for Multi-Crate PR",
                    &format!(
                        "This PR changes multiple crates: **{}**\n\nWhen a PR affects multiple crates, you must specify a scope in the title to indicate the primary crate being changed.\n\n**Fix:** Change `{}:` to `{}(crate-name):`",
                        changed_crates.join("**, **"),
                        parsed.commit_type,
                        parsed.commit_type
                    ),
                    None,
                );

                bail!("{}", error_msg);
            }

            println!("  ⚠ Cannot verify breaking flag (no crate detected in changed files)");
            ci::warning("Cannot verify breaking flag - no crate detected in changed files");
            return Ok(());
        }

        let crate_name = crate_to_check.expect("Checked above");

        let semver_result = semver::check_crate(workspace_root, &crate_name)?;

        if !semver_result.is_released {
            println!("  ✓ Crate not yet released, breaking flag not applicable");
            return Ok(());
        }

        let should_be_breaking = semver_result.has_breaking_changes;

        if parsed.breaking && !should_be_breaking {
            let error_msg =
                "Title has `!` (breaking) but cargo-semver-checks found NO breaking API changes.";
            let help = "Either:\n- Remove the `!` from the title, or\n- Explain why this is a breaking change (behavioral, not API)";

            ci::error(error_msg);
            ci::write_failure_summary(
                "Breaking Change Flag Incorrect",
                &format!(
                    "The PR title `{}` is marked as breaking (`!`), but `cargo-semver-checks` found **no breaking API changes**.",
                    pr_info.title
                ),
                Some(help),
            );

            bail!("{}\n{}", error_msg, help);
        } else if !parsed.breaking && should_be_breaking {
            let error_msg = format!(
                "Title is missing `!` but cargo-semver-checks detected BREAKING API changes.\nAdd `!` after the type: `{}!:`",
                parsed.commit_type
            );

            let mut details = format!(
                "The PR title `{}` is **not** marked as breaking, but `cargo-semver-checks` detected breaking API changes.\n\n",
                pr_info.title
            );
            details.push_str(&format!(
                "**Fix:** Change `{}:` to `{}!:`",
                parsed.commit_type, parsed.commit_type
            ));

            if let Some(ref output) = semver_result.output {
                details.push_str("\n\n### Breaking changes detected\n\n```\n");
                details.push_str(output);
                details.push_str("\n```");
            }

            ci::error(&error_msg);
            ci::write_failure_summary("Missing Breaking Change Flag", &details, None);

            bail!("{}", error_msg);
        } else {
            println!("  ✓ Breaking flag matches semver analysis");
        }

        Ok(())
    }
}
