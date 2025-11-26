//! Validate PR title

use crate::core::{ci, conventional, semver};
use clap::Args;
use miette::{bail, IntoDiagnostic, Result};
use std::path::Path;
use std::process::Command;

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
        let (pr_number, title) = self.get_pr_title(workspace_root)?;

        println!("Validating PR #{} title: {}", pr_number, title);

        // Validate conventional commit format
        let parsed = match conventional::ConventionalCommit::parse(&title) {
            Some(p) => {
                println!("  ✓ Title follows conventional commit format");
                p
            }
            None => {
                let error_msg = format!(
                    "PR title is not a valid conventional commit:\n  \"{}\"",
                    title
                );

                ci::error(&error_msg);
                ci::write_failure_summary(
                    "PR Title Validation Failed",
                    &format!(
                        "The PR title `{}` does not follow conventional commit format.",
                        title
                    ),
                    Some(conventional::CONVENTIONAL_COMMIT_HELP),
                );

                bail!("{}\n{}", error_msg, conventional::CONVENTIONAL_COMMIT_HELP);
            }
        };

        // Validate breaking flag against semver
        self.validate_breaking(workspace_root, &parsed, &title)?;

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

    fn get_pr_title(&self, workspace_root: &Path) -> Result<(u32, String)> {
        let pr_arg = match self.pr_number {
            Some(n) => n.to_string(),
            None => String::new(),
        };

        let mut args = vec!["pr", "view", "--json", "number,title"];
        if !pr_arg.is_empty() {
            args.push(&pr_arg);
        }

        let output = Command::new("gh")
            .args(&args)
            .current_dir(workspace_root)
            .output()
            .into_diagnostic()?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            if stderr.contains("no pull requests found") || stderr.contains("Could not resolve") {
                bail!("No PR found for current branch. Create a PR first with `just pr`");
            }
            bail!("Failed to get PR info: {}", stderr);
        }

        let json: serde_json::Value = serde_json::from_slice(&output.stdout).into_diagnostic()?;

        Ok((
            json["number"].as_u64().unwrap_or(0) as u32,
            json["title"].as_str().unwrap_or("").to_string(),
        ))
    }

    fn validate_breaking(
        &self,
        workspace_root: &Path,
        parsed: &conventional::ConventionalCommit,
        title: &str,
    ) -> Result<()> {
        // Determine which crate to check
        let crate_to_check = self
            .crate_path
            .as_ref()
            .and_then(|p| {
                Path::new(p)
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
            })
            .or_else(|| parsed.scope.clone());

        let Some(crate_name) = crate_to_check else {
            println!("  ⚠ Cannot verify breaking flag (no crate scope detected)");
            ci::warning("Cannot verify breaking flag - no crate scope detected in PR title");
            return Ok(());
        };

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
                    title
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
                title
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
