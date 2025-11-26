//! Validate PR title, body, and changeset
//!
//! This combines the previous `pr validate title`, `pr validate body`, and
//! `pr validate changeset` commands into a single unified command.

use crate::core::{changeset, ci, conventional, git, github, semver};
use cargo_metadata::MetadataCommand;
use clap::Args;
use miette::{bail, IntoDiagnostic, Result};
use std::path::Path;

/// Required sections in PR body
const REQUIRED_SECTIONS: &[(&str, &str)] = &[
    ("## Change", "Describe what this PR changes and why"),
    ("## Impact", "Who is affected? What are the risks?"),
    (
        "## Review Strategy",
        "How should reviewers approach this PR?",
    ),
];

/// Checkbox pattern that bypasses changeset requirement when checked
const BYPASS_CHECKBOX_CHECKED: &str = "- [x] No changeset required";
/// Checkbox pattern when unchecked
const BYPASS_CHECKBOX_UNCHECKED: &str = "- [ ] No changeset required";

/// Help text for PR body format
pub const PR_BODY_HELP: &str = r#"
PR body must contain the following sections:

## Change
Describe what this PR changes. What problem does it solve?
What is the approach taken?

## Impact
Who is affected by this change? What are the risks?
Are there any breaking changes? Performance implications?

## Review Strategy
How should reviewers approach this PR?
What areas need the most attention?
Are there specific test scenarios to verify?
"#;

#[derive(Args)]
pub struct PrCmd {
    /// PR number to validate (uses current branch's PR if not specified)
    #[arg(value_name = "PR_NUMBER")]
    pub pr_number: Option<u32>,

    /// Path to the crate being changed (for semver checking)
    #[arg(long)]
    pub crate_path: Option<String>,

    /// Skip title validation
    #[arg(long)]
    pub skip_title: bool,

    /// Skip body validation
    #[arg(long)]
    pub skip_body: bool,

    /// Skip changeset validation
    #[arg(long)]
    pub skip_changeset: bool,
}

impl PrCmd {
    pub fn run(&self, workspace_root: &Path) -> Result<()> {
        let pr_info = github::get_pr_info(workspace_root, self.pr_number)?;

        println!("Validating PR #{}: {}", pr_info.number, pr_info.title);
        println!();

        let mut all_passed = true;

        // Title validation
        if !self.skip_title {
            match self.validate_title(workspace_root, &pr_info) {
                Ok(()) => println!("Title validation passed\n"),
                Err(e) => {
                    all_passed = false;
                    eprintln!("Title validation failed: {}\n", e);
                }
            }
        }

        // Body validation
        if !self.skip_body {
            match self.validate_body(&pr_info) {
                Ok(()) => println!("Body validation passed\n"),
                Err(e) => {
                    all_passed = false;
                    eprintln!("Body validation failed: {}\n", e);
                }
            }
        }

        // Changeset validation
        if !self.skip_changeset {
            match self.validate_changeset(workspace_root, &pr_info) {
                Ok(()) => println!("Changeset validation passed\n"),
                Err(e) => {
                    all_passed = false;
                    eprintln!("Changeset validation failed: {}\n", e);
                }
            }
        }

        if all_passed {
            println!("All PR validations passed");
            Ok(())
        } else {
            bail!("One or more PR validations failed");
        }
    }

    fn validate_title(&self, workspace_root: &Path, pr_info: &github::PrInfo) -> Result<()> {
        println!("Validating title: {}", pr_info.title);

        // Validate conventional commit format
        let parsed = match conventional::ConventionalCommit::parse(&pr_info.title) {
            Some(p) => {
                println!("  Title follows conventional commit format");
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
        self.validate_breaking(workspace_root, &parsed, pr_info)?;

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

        // Determine which crate to check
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

            println!("  Cannot verify breaking flag (no crate detected in changed files)");
            ci::warning("Cannot verify breaking flag - no crate detected in changed files");
            return Ok(());
        }

        let crate_name = crate_to_check.expect("Checked above");

        let semver_result = semver::check_crate(workspace_root, &crate_name)?;

        if !semver_result.is_released {
            println!("  Crate not yet released, breaking flag not applicable");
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
            println!("  Breaking flag matches semver analysis");
        }

        Ok(())
    }

    fn validate_body(&self, pr_info: &github::PrInfo) -> Result<()> {
        println!("Validating body...");

        // Skip validation for release PRs
        if pr_info.title.starts_with("release:") {
            println!("  Skipping body validation for release PR");
            ci::write_success_summary(
                "PR Body Validation Skipped",
                "Release PRs use a different format and are exempt from body validation.",
            );
            return Ok(());
        }

        let mut missing_sections = Vec::new();
        let mut found_sections = Vec::new();

        for (section, description) in REQUIRED_SECTIONS {
            if pr_info.body.contains(section) {
                found_sections.push((*section, *description));
                println!("  Found {}", section);
            } else {
                missing_sections.push((*section, *description));
                println!("  Missing {}", section);
            }
        }

        if missing_sections.is_empty() {
            ci::write_success_summary(
                "PR Body Validation Passed",
                &format!(
                    "All required sections present:\n{}",
                    found_sections
                        .iter()
                        .map(|(s, _)| format!("- {}", s))
                        .collect::<Vec<_>>()
                        .join("\n")
                ),
            );
            Ok(())
        } else {
            let missing_list: Vec<_> = missing_sections
                .iter()
                .map(|(s, d)| format!("- **{}** - {}", s, d))
                .collect();

            let error_msg = format!(
                "PR body is missing required sections: {}",
                missing_sections
                    .iter()
                    .map(|(s, _)| *s)
                    .collect::<Vec<_>>()
                    .join(", ")
            );

            ci::error(&error_msg);
            ci::write_failure_summary(
                "PR Body Validation Failed",
                &format!(
                    "The following required sections are missing:\n\n{}\n\n### Template\n\nAdd these sections to your PR description:\n\n```markdown\n## Change\n\n<!-- Describe what this PR changes -->\n\n## Impact\n\n<!-- Who is affected? What are the risks? -->\n\n## Review Strategy\n\n<!-- How should reviewers approach this? -->\n```",
                    missing_list.join("\n")
                ),
                None,
            );

            bail!("{}\n{}", error_msg, PR_BODY_HELP);
        }
    }

    fn validate_changeset(&self, workspace_root: &Path, pr_info: &github::PrInfo) -> Result<()> {
        let base_ref = pr_info.base_ref();

        println!("Validating changesets...");

        // Check for bypass checkbox
        if Self::has_bypass_checkbox(&pr_info.body) {
            println!("  Changeset validation bypassed (checkbox checked)");
            ci::write_success_summary(
                "Changeset Validation Skipped",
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
            println!("  No library crates changed, changeset not required");
            ci::write_success_summary(
                "Changeset Validation Passed",
                "No library crates were changed in this PR, so no changeset is required.",
            );
            return Ok(());
        }

        println!("  Changed crates: {}", changed_crates.join(", "));

        // Check for new changeset files in the PR
        let new_changesets = self.find_new_changeset_files(workspace_root, &base_ref)?;
        let changesets_by_crate = self.map_changesets_to_crates(&new_changesets, &changed_crates);

        // Find crates that are missing changesets
        let crates_with_changesets: std::collections::HashSet<_> =
            changesets_by_crate.keys().cloned().collect();
        let changed_crates_set: std::collections::HashSet<_> =
            changed_crates.iter().cloned().collect();
        let missing_changesets: Vec<_> = changed_crates_set
            .difference(&crates_with_changesets)
            .cloned()
            .collect();

        if !missing_changesets.is_empty() {
            let has_checkbox = Self::has_bypass_checkbox_present(&pr_info.body);
            let missing_list = missing_changesets.join(", ");

            let (error_msg, details) = if has_checkbox {
                (
                    format!(
                        "Missing changeset files for: {}\n\nEither add changeset files or check the \"No changeset required\" checkbox.",
                        missing_list
                    ),
                    format!(
                        "The following crates are missing changeset files:\n\n- {}\n\n\
                        **How to fix:**\n\n\
                        **Option 1:** Add a changeset file for each crate at `<crate>/changesets/<description>.md`:\n\
                        ```yaml\n\
                        ---\n\
                        type: feat\n\
                        description: your change description\n\
                        ---\n\n\
                        Optional longer description.\n\
                        ```\n\n\
                        Use `feat!` or `fix!` etc. for breaking changes.\n\n\
                        **Option 2:** Check the \"No changeset required\" checkbox in the PR description if this change doesn't affect users.",
                        missing_changesets.join("\n- ")
                    ),
                )
            } else {
                (
                    format!(
                        "Missing changeset files for: {}\n\nPR description is also missing the changeset checkbox.",
                        missing_list
                    ),
                    format!(
                        "The following crates are missing changeset files:\n\n- {}\n\n\
                        The PR description is also missing the changeset section from the PR template.\n\n\
                        **How to fix:**\n\n\
                        **Option 1:** Add a changeset file for each crate at `<crate>/changesets/<description>.md`:\n\
                        ```yaml\n\
                        ---\n\
                        type: feat\n\
                        description: your change description\n\
                        ---\n\n\
                        Optional longer description.\n\
                        ```\n\n\
                        **Option 2:** Add this to your PR description and check the box:\n\
                        ```\n\
                        ## Changeset\n\n\
                        - [x] No changeset required (CI, docs, or internal tooling only)\n\
                        ```",
                        missing_changesets.join("\n- ")
                    ),
                )
            };

            ci::error(&error_msg);
            ci::write_failure_summary("Missing Changeset Files", &details, None);

            bail!("{}", error_msg);
        }

        println!("  Found {} changeset file(s)", new_changesets.len());

        // Validate each changeset file
        let mut changeset_breaking = false;
        let mut all_errors: Vec<(String, Vec<String>)> = Vec::new();

        for changeset_path in &new_changesets {
            let content = std::fs::read_to_string(changeset_path).into_diagnostic()?;
            let validation = changeset::validate(&content);
            let filename = changeset_path
                .file_name()
                .unwrap()
                .to_string_lossy()
                .to_string();

            if !validation.errors.is_empty() {
                all_errors.push((filename.clone(), validation.errors));
            }

            if validation.breaking {
                changeset_breaking = true;
            }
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
        if title_breaking && !changeset_breaking {
            let error_msg = "PR title is marked as breaking (`!`) but changeset is not.\n\n\
                Add `!` after the type in your changeset file (e.g., `type: feat!` instead of `type: feat`)";

            ci::error(error_msg);
            ci::write_failure_summary(
                "Changeset Breaking Flag Mismatch",
                "The PR title indicates a **breaking change** (`!`), but the changeset file is not marked as breaking.\n\n\
                **How to fix:**\n\n\
                Update your changeset file to use `!` after the type:\n\
                ```yaml\n\
                ---\n\
                type: feat!\n\
                description: your description here\n\
                ---\n\
                ```",
                None,
            );

            bail!("{}", error_msg);
        } else if !title_breaking && changeset_breaking {
            let error_msg = "Changeset is marked as breaking (`!`) but PR title is not.\n\n\
                Add `!` after the type in your PR title (e.g., `feat!:` instead of `feat:`)";

            ci::error(error_msg);
            ci::write_failure_summary(
                "PR Title Breaking Flag Mismatch",
                "The changeset file indicates a **breaking change** (`!`), but the PR title is not marked as breaking.\n\n\
                **How to fix:**\n\n\
                Update your PR title to include `!` after the type:\n\
                ```\n\
                feat!: your description here\n\
                ```",
                None,
            );

            bail!("{}", error_msg);
        }

        println!("  Changeset format valid");
        println!("  Breaking flag matches PR title");

        ci::write_success_summary(
            "Changeset Validation Passed",
            &format!(
                "- **Changeset files:** {}\n- **Breaking change:** {}",
                new_changesets.len(),
                if changeset_breaking { "Yes" } else { "No" }
            ),
        );

        Ok(())
    }

    fn has_bypass_checkbox(body: &str) -> bool {
        body.contains(BYPASS_CHECKBOX_CHECKED)
    }

    fn has_bypass_checkbox_present(body: &str) -> bool {
        body.contains(BYPASS_CHECKBOX_CHECKED) || body.contains(BYPASS_CHECKBOX_UNCHECKED)
    }

    fn find_new_changeset_files(
        &self,
        workspace_root: &Path,
        base_ref: &str,
    ) -> Result<Vec<std::path::PathBuf>> {
        let changed_files = git::get_changed_files(workspace_root, base_ref)?;

        let changeset_files: Vec<_> = changed_files
            .into_iter()
            .filter(|f| f.contains("/changesets/") && f.ends_with(".md"))
            .map(|f| workspace_root.join(f))
            .filter(|p| p.exists())
            .collect();

        Ok(changeset_files)
    }

    fn map_changesets_to_crates(
        &self,
        changeset_files: &[std::path::PathBuf],
        changed_crates: &[String],
    ) -> std::collections::HashMap<String, Vec<std::path::PathBuf>> {
        let mut result: std::collections::HashMap<String, Vec<std::path::PathBuf>> =
            std::collections::HashMap::new();

        let crate_paths = self.get_crate_paths(changed_crates);

        for changeset_path in changeset_files {
            for (crate_name, crate_path) in &crate_paths {
                if changeset_path.starts_with(crate_path) {
                    result
                        .entry(crate_name.clone())
                        .or_default()
                        .push(changeset_path.clone());
                    break;
                }
            }
        }

        result
    }

    fn get_crate_paths(&self, crate_names: &[String]) -> Vec<(String, std::path::PathBuf)> {
        let Ok(metadata) = MetadataCommand::new().exec() else {
            return Vec::new();
        };

        let crate_set: std::collections::HashSet<_> = crate_names.iter().collect();

        metadata
            .workspace_members
            .iter()
            .filter_map(|member_id| {
                metadata
                    .packages
                    .iter()
                    .find(|p| &p.id == member_id)
                    .filter(|p| crate_set.contains(&p.name))
                    .and_then(|p| {
                        p.manifest_path
                            .parent()
                            .map(|path| (p.name.clone(), path.as_std_path().to_path_buf()))
                    })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_bypass_checkbox_checked() {
        let body = "## Description\nSome description\n\n- [x] No changeset required\n\n## More";
        assert!(PrCmd::has_bypass_checkbox(body));
        assert!(PrCmd::has_bypass_checkbox_present(body));
    }

    #[test]
    fn test_bypass_checkbox_unchecked() {
        let body = "## Description\nSome description\n\n- [ ] No changeset required\n\n## More";
        assert!(!PrCmd::has_bypass_checkbox(body));
        assert!(PrCmd::has_bypass_checkbox_present(body));
    }

    #[test]
    fn test_bypass_checkbox_missing() {
        let body = "## Description\nSome description\n\n## More";
        assert!(!PrCmd::has_bypass_checkbox(body));
        assert!(!PrCmd::has_bypass_checkbox_present(body));
    }
}
