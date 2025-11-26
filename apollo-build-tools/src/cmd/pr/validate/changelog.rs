//! Validate PR has changelog file with correct breaking flag

use crate::changelog_rollup::ChangelogCollector;
use crate::core::{ci, conventional, git, semver};
use clap::Args;
use miette::{bail, IntoDiagnostic, Result};
use std::path::Path;
use std::process::Command;

#[derive(Args)]
pub struct ChangelogCmd {
    /// PR number to validate (uses current branch's PR if not specified)
    #[arg(value_name = "PR_NUMBER")]
    pub pr_number: Option<u32>,
}

struct PrInfo {
    number: u32,
    title: String,
    base_ref: String,
}

impl ChangelogCmd {
    pub fn run(&self, workspace_root: &Path) -> Result<()> {
        let pr_info = self.get_pr_info(workspace_root)?;

        println!(
            "Validating changelog for PR #{}: {}",
            pr_info.number, pr_info.title
        );

        // Parse PR title to get breaking flag
        let parsed_title = conventional::ConventionalCommit::parse(&pr_info.title);
        let title_breaking = parsed_title.as_ref().map(|p| p.breaking).unwrap_or(false);

        // Detect changed crates (excluding build tools)
        let changed_crates: Vec<_> =
            semver::detect_changed_crates(workspace_root, &pr_info.base_ref)?
                .into_iter()
                .filter(|c| c != "apollo-build-tools")
                .collect();

        if changed_crates.is_empty() {
            println!("  ✓ No library crates changed, changelog not required");
            ci::write_success_summary(
                "Changelog Validation Passed",
                "No library crates were changed in this PR, so no changelog is required.",
            );
            return Ok(());
        }

        println!("  Changed crates: {}", changed_crates.join(", "));

        // Check for new changelog files in the PR
        let new_changelogs = self.find_new_changelog_files(workspace_root, &pr_info.base_ref)?;

        if new_changelogs.is_empty() {
            let error_msg = format!(
                "No changelog file found.\n\nThis PR changes: {}\n\nPlease add a changelog file in `<crate>/changelogs/<description>.md`",
                changed_crates.join(", ")
            );

            ci::error(&error_msg);
            ci::write_failure_summary(
                "Missing Changelog File",
                &format!(
                    "This PR changes the following crates but no changelog file was found:\n\n- {}\n\n\
                    **How to fix:**\n\n\
                    1. Run `apollo-build-tools changelog generate <crate-path>` to create a changelog entry\n\
                    2. Or manually create a file in `<crate>/changelogs/<description>.md` with format:\n\
                    ```\n\
                    feat: short description\n\n\
                    Optional longer description.\n\
                    ```\n\n\
                    Use `feat!:` or `fix!:` etc. for breaking changes.",
                    changed_crates.join("\n- ")
                ),
                None,
            );

            bail!("{}", error_msg);
        }

        println!("  Found {} changelog file(s):", new_changelogs.len());
        for path in &new_changelogs {
            println!("    - {}", path.display());
        }

        // Validate each changelog file
        let collector = ChangelogCollector::new(workspace_root);
        let mut changelog_breaking = false;

        for changelog_path in &new_changelogs {
            let content = std::fs::read_to_string(changelog_path).into_diagnostic()?;
            let (_, breaking) = collector.parse_change_type_from_content(&content);

            if breaking {
                changelog_breaking = true;
            }

            println!(
                "    {} breaking: {}",
                changelog_path.file_name().unwrap().to_string_lossy(),
                if breaking { "yes" } else { "no" }
            );
        }

        // Validate breaking flag consistency
        if title_breaking && !changelog_breaking {
            let error_msg = "PR title is marked as breaking (`!`) but changelog is not.\n\n\
                Add `!` after the type in your changelog file (e.g., `feat!:` instead of `feat:`)";

            ci::error(error_msg);
            ci::write_failure_summary(
                "Changelog Breaking Flag Mismatch",
                "The PR title indicates a **breaking change** (`!`), but the changelog file is not marked as breaking.\n\n\
                **How to fix:**\n\n\
                Update your changelog file to use `!` after the type:\n\
                ```\n\
                feat!: your description here\n\
                ```",
                None,
            );

            bail!("{}", error_msg);
        } else if !title_breaking && changelog_breaking {
            let error_msg = "Changelog is marked as breaking (`!`) but PR title is not.\n\n\
                Add `!` after the type in your PR title (e.g., `feat!:` instead of `feat:`)";

            ci::error(error_msg);
            ci::write_failure_summary(
                "PR Title Breaking Flag Mismatch",
                "The changelog file indicates a **breaking change** (`!`), but the PR title is not marked as breaking.\n\n\
                **How to fix:**\n\n\
                Update your PR title to include `!` after the type:\n\
                ```\n\
                feat!: your description here\n\
                ```",
                None,
            );

            bail!("{}", error_msg);
        }

        println!("  ✓ Changelog breaking flag matches PR title");

        ci::write_success_summary(
            "Changelog Validation Passed",
            &format!(
                "- **Changelog files:** {}\n- **Breaking change:** {}",
                new_changelogs.len(),
                if changelog_breaking { "Yes" } else { "No" }
            ),
        );

        println!("\n✅ Changelog validation passed");
        Ok(())
    }

    fn get_pr_info(&self, workspace_root: &Path) -> Result<PrInfo> {
        let pr_arg = match self.pr_number {
            Some(n) => n.to_string(),
            None => String::new(),
        };

        let mut args = vec!["pr", "view", "--json", "number,title,baseRefName"];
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
                bail!("No PR found for current branch. Create a PR first.");
            }
            bail!("Failed to get PR info: {}", stderr);
        }

        let json: serde_json::Value = serde_json::from_slice(&output.stdout).into_diagnostic()?;

        Ok(PrInfo {
            number: json["number"].as_u64().unwrap_or(0) as u32,
            title: json["title"].as_str().unwrap_or("").to_string(),
            base_ref: format!("origin/{}", json["baseRefName"].as_str().unwrap_or("main")),
        })
    }

    fn find_new_changelog_files(
        &self,
        workspace_root: &Path,
        base_ref: &str,
    ) -> Result<Vec<std::path::PathBuf>> {
        // Get files added or modified in this PR
        let changed_files = git::get_changed_files(workspace_root, base_ref)?;

        let changelog_files: Vec<_> = changed_files
            .into_iter()
            .filter(|f| f.contains("/changelogs/") && f.ends_with(".md"))
            .map(|f| workspace_root.join(f))
            .filter(|p| p.exists())
            .collect();

        Ok(changelog_files)
    }
}
