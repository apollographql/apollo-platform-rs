//! Validate PR has changelog file with correct format and breaking flag

use crate::core::{changeset, ci, conventional, git, github, semver};
use clap::Args;
use miette::{bail, IntoDiagnostic, Result};
use std::path::Path;

/// Checkbox text that bypasses changelog requirement when checked
const BYPASS_CHECKBOX: &str = "- [x] No changeset required";

#[derive(Args)]
pub struct ChangelogCmd {
    /// PR number to validate (uses current branch's PR if not specified)
    #[arg(value_name = "PR_NUMBER")]
    pub pr_number: Option<u32>,
}

impl ChangelogCmd {
    pub fn run(&self, workspace_root: &Path) -> Result<()> {
        let pr_info = github::get_pr_info(workspace_root, self.pr_number)?;
        let base_ref = pr_info.base_ref();

        println!(
            "Validating changelog for PR #{}: {}",
            pr_info.number, pr_info.title
        );

        // Check for bypass checkbox
        if Self::has_bypass_checkbox(&pr_info.body) {
            println!("  ✓ Changelog validation bypassed (checkbox checked)");
            ci::write_success_summary(
                "Changelog Validation Skipped",
                "The \"No changeset required\" checkbox was checked in the PR description.\n\n\
                 This bypass should only be used for changes that don't affect users (e.g., CI fixes, internal refactoring).",
            );
            return Ok(());
        }

        // Parse PR title to get breaking flag
        let parsed_title = conventional::ConventionalCommit::parse(&pr_info.title);
        let title_breaking = parsed_title.as_ref().map(|p| p.breaking).unwrap_or(false);

        // Detect changed crates
        let changed_crates = semver::detect_changed_crates(workspace_root, &base_ref)?;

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
        let new_changelogs = self.find_new_changelog_files(workspace_root, &base_ref)?;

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
                    Add a changeset file at `<crate>/changelogs/<description>.md`:\n\
                    ```yaml\n\
                    ---\n\
                    type: feat\n\
                    description: your change description\n\
                    ---\n\n\
                    Optional longer description.\n\
                    ```\n\n\
                    Use `feat!` or `fix!` etc. for breaking changes.\n\n\
                    Or check \"No changeset required\" in the PR description if this change doesn't affect users.",
                    changed_crates.join("\n- ")
                ),
                None,
            );

            bail!("{}", error_msg);
        }

        println!("  Found {} changelog file(s):", new_changelogs.len());

        // Validate each changelog file
        let mut changelog_breaking = false;
        let mut all_errors: Vec<(String, Vec<String>)> = Vec::new();

        for changelog_path in &new_changelogs {
            let content = std::fs::read_to_string(changelog_path).into_diagnostic()?;
            let validation = changeset::validate(&content);
            let filename = changelog_path
                .file_name()
                .unwrap()
                .to_string_lossy()
                .to_string();

            if !validation.errors.is_empty() {
                all_errors.push((filename.clone(), validation.errors));
            }

            if validation.breaking {
                changelog_breaking = true;
            }

            println!(
                "    {} breaking: {}",
                filename,
                if validation.breaking { "yes" } else { "no" }
            );
        }

        // Report format errors
        if !all_errors.is_empty() {
            let error_details: Vec<String> = all_errors
                .iter()
                .map(|(file, errors)| format!("**{}:**\n  - {}", file, errors.join("\n  - ")))
                .collect();

            let error_msg = format!(
                "Invalid changeset format:\n\n{}",
                error_details.join("\n\n")
            );

            ci::error(&error_msg);
            ci::write_failure_summary(
                "Invalid Changeset Format",
                &format!(
                    "The following changeset files have format errors:\n\n{}\n\n\
                    **Required format:**\n\
                    ```yaml\n\
                    ---\n\
                    type: feat|fix|refactor|perf|docs|test|chore (add ! for breaking)\n\
                    description: short description of the change\n\
                    ---\n\
                    ```",
                    error_details.join("\n\n")
                ),
                None,
            );

            bail!("{}", error_msg);
        }

        // Validate breaking flag consistency
        if title_breaking && !changelog_breaking {
            let error_msg = "PR title is marked as breaking (`!`) but changelog is not.\n\n\
                Add `!` after the type in your changelog file (e.g., `type: feat!` instead of `type: feat`)";

            ci::error(error_msg);
            ci::write_failure_summary(
                "Changelog Breaking Flag Mismatch",
                "The PR title indicates a **breaking change** (`!`), but the changelog file is not marked as breaking.\n\n\
                **How to fix:**\n\n\
                Update your changelog file to use `!` after the type:\n\
                ```yaml\n\
                ---\n\
                type: feat!\n\
                description: your description here\n\
                ---\n\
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

        println!("  ✓ Changelog format valid");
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

    /// Check if the PR body contains the bypass checkbox (checked)
    fn has_bypass_checkbox(body: &str) -> bool {
        body.contains(BYPASS_CHECKBOX)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_bypass_checkbox_checked() {
        let body = "## Description\nSome description\n\n- [x] No changeset required\n\n## More";
        assert!(ChangelogCmd::has_bypass_checkbox(body));
    }

    #[test]
    fn test_bypass_checkbox_unchecked() {
        let body = "## Description\nSome description\n\n- [ ] No changeset required\n\n## More";
        assert!(!ChangelogCmd::has_bypass_checkbox(body));
    }

    #[test]
    fn test_bypass_checkbox_missing() {
        let body = "## Description\nSome description\n\n## More";
        assert!(!ChangelogCmd::has_bypass_checkbox(body));
    }
}
