//! Validate PR title

use crate::core::{conventional, semver};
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
                bail!(
                    "PR title is not a valid conventional commit:\n  \"{}\"\n{}",
                    title,
                    conventional::CONVENTIONAL_COMMIT_HELP
                );
            }
        };

        // Validate breaking flag against semver
        self.validate_breaking(workspace_root, &parsed)?;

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
    ) -> Result<()> {
        // Determine which crate to check
        let crate_to_check = self
            .crate_path
            .as_ref()
            .map(|p| {
                Path::new(p)
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
            })
            .flatten()
            .or_else(|| parsed.scope.clone());

        let Some(crate_name) = crate_to_check else {
            println!("  ⚠ Cannot verify breaking flag (no crate scope detected)");
            return Ok(());
        };

        let semver_result = semver::check_crate(workspace_root, &crate_name)?;

        if !semver_result.is_released {
            println!("  ✓ Crate not yet released, breaking flag not applicable");
            return Ok(());
        }

        let should_be_breaking = semver_result.has_breaking_changes;

        if parsed.breaking && !should_be_breaking {
            bail!(
                "Title has `!` (breaking) but cargo-semver-checks found NO breaking API changes.\n\
                 Either:\n\
                 - Remove the `!` from the title, or\n\
                 - Explain why this is a breaking change (behavioral, not API)"
            );
        } else if !parsed.breaking && should_be_breaking {
            let mut msg = format!(
                "Title is missing `!` but cargo-semver-checks detected BREAKING API changes.\n\
                 Add `!` after the type: `{}!:`",
                parsed.commit_type
            );
            if let Some(ref output) = semver_result.output {
                msg.push_str("\n\nBreaking changes detected:\n");
                msg.push_str(output);
            }
            bail!("{}", msg);
        } else {
            println!("  ✓ Breaking flag matches semver analysis");
        }

        Ok(())
    }
}
