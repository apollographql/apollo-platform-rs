//! PR changeset validation

use crate::changelog_rollup::ChangelogCollector;
use crate::cmd::release::ReleaseBranchInfo;
use crate::core::services::Context;
use crate::core::{changeset, ci, conventional, github, semver};
use crate::release_plan::create_release_plan;
use crate::workspace::Workspace;
use cargo_metadata::MetadataCommand;
use miette::{IntoDiagnostic, Result, bail};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

/// Checkbox pattern that bypasses changeset requirement when checked
const BYPASS_CHECKBOX_CHECKED: &str = "- [x] No changeset required";
/// Checkbox pattern when unchecked
const BYPASS_CHECKBOX_UNCHECKED: &str = "- [ ] No changeset required";

/// Validate changeset files exist for changed crates
pub fn validate(ctx: &Context, pr_info: &github::PrInfo) -> Result<()> {
    let base_ref = pr_info.base_ref();

    println!("Validating changesets...");

    // Skip changeset validation for dependency update PRs (Renovate/Dependabot)
    if is_dependency_update_pr(&pr_info.title) {
        println!("  Skipping changeset validation for dependency update PR");
        ci::write_success_summary(
            "Changeset Validation Skipped",
            "Dependency update PRs (chore(deps) or fix(deps)) are exempt from changeset requirements.",
        );
        return Ok(());
    }

    // Skip changeset validation for reconciliation PRs
    if super::body::is_reconciliation_pr(&pr_info.title) {
        println!("  Skipping changeset validation for reconciliation PR");
        ci::write_success_summary(
            "Changeset Validation Skipped",
            "Reconciliation PRs merge released changes back to main and are exempt from changeset requirements.",
        );
        return Ok(());
    }

    // Check for bypass checkbox
    if has_bypass_checkbox(&pr_info.body) {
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
    let changed_crates = semver::detect_changed_crates(ctx, &base_ref)?;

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
    let new_changesets = find_new_changeset_files(ctx, &base_ref)?;
    let changesets_by_crate = map_changesets_to_crates(&new_changesets, &changed_crates);

    // Find crates that are missing changesets
    let crates_with_changesets: HashSet<_> = changesets_by_crate.keys().cloned().collect();
    let changed_crates_set: HashSet<_> = changed_crates.iter().cloned().collect();
    let missing_changesets: Vec<_> = changed_crates_set
        .difference(&crates_with_changesets)
        .cloned()
        .collect();

    if !missing_changesets.is_empty() {
        let has_checkbox = has_bypass_checkbox_present(&pr_info.body);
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

/// Validate that no unprocessed changesets remain (for release PRs)
///
/// When a release PR is created (from -final branch to release branch),
/// all changesets should have been rolled up into CHANGELOG.md.
/// If any changesets remain, it means someone accidentally cherry-picked
/// a commit directly onto the final branch instead of the release branch.
pub fn validate_no_unprocessed(ctx: &Context, pr_info: &github::PrInfo) -> Result<()> {
    let workspace_root = ctx.workspace_root();
    println!("Validating no unprocessed changesets...");

    // Check if this is a release PR (title starts with "release:")
    if !pr_info.title.starts_with("release:") {
        println!("  Not a release PR, skipping validation");
        return Ok(());
    }

    // Parse the base branch to get release info
    let base_ref = pr_info.base_ref();
    let branch_name = base_ref.strip_prefix("origin/").unwrap_or(&base_ref);
    let Some(info) = ReleaseBranchInfo::parse(branch_name) else {
        println!("  Base branch is not a release branch, skipping validation");
        return Ok(());
    };

    // Load workspace and get release plan
    let workspace = Workspace::load(workspace_root)?;
    let plan = create_release_plan(&workspace, &info.primary_crate)?;

    // Check each releasing crate for unprocessed changesets
    let collector = ChangelogCollector::new(workspace_root);
    let mut crates_with_changesets = Vec::new();

    for release in &plan.releases {
        let crate_info = workspace.get_crate(&release.name).unwrap();
        let crate_path = workspace_root.join(&crate_info.path);
        let entries = collector.collect(&crate_path)?;

        if !entries.is_empty() {
            let filenames: Vec<_> = entries
                .iter()
                .map(|e| {
                    e.file_path
                        .file_name()
                        .unwrap()
                        .to_string_lossy()
                        .to_string()
                })
                .collect();
            crates_with_changesets.push((release.name.clone(), filenames));
        }
    }

    if !crates_with_changesets.is_empty() {
        let details: Vec<String> = crates_with_changesets
            .iter()
            .map(|(crate_name, files)| {
                format!("**{}:**\n  - {}", crate_name, files.join("\n  - "))
            })
            .collect();

        let error_msg = format!(
            "Release PR has unprocessed changesets in: {}\n\n\
            These changesets should have been rolled up into CHANGELOG.md.\n\n\
            This usually means a commit was cherry-picked directly onto the -final branch \
            instead of the release branch. Cherry-pick onto the release branch instead, \
            and CI will automatically update the -final branch with the rolled-up changelog.",
            crates_with_changesets
                .iter()
                .map(|(name, _)| name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        );

        ci::error(&error_msg);
        ci::write_failure_summary(
            "Unprocessed Changesets in Release PR",
            &format!(
                "The following crates have changeset files that should have been rolled up:\n\n{}\n\n\
                **How this happens:**\n\
                A commit was cherry-picked directly onto the `-final` branch instead of the release branch.\n\n\
                **How to fix:**\n\
                1. Cherry-pick the commit onto the release branch (e.g., `release/crate@1.0.0`)\n\
                2. CI will automatically update the `-final` branch with the rolled-up changelog\n\
                3. The `-final` branch should never be modified directly",
                details.join("\n\n")
            ),
            None,
        );

        bail!("{}", error_msg);
    }

    println!("  No unprocessed changesets found");
    ci::write_success_summary(
        "Release PR Validation Passed",
        "All changesets have been properly rolled up into CHANGELOG.md.",
    );

    Ok(())
}

pub fn has_bypass_checkbox(body: &str) -> bool {
    body.contains(BYPASS_CHECKBOX_CHECKED)
}

pub fn has_bypass_checkbox_present(body: &str) -> bool {
    body.contains(BYPASS_CHECKBOX_CHECKED) || body.contains(BYPASS_CHECKBOX_UNCHECKED)
}

/// Check if this is a dependency update PR (Renovate/Dependabot)
pub fn is_dependency_update_pr(title: &str) -> bool {
    title.contains("chore(deps)") || title.contains("fix(deps)")
}

fn find_new_changeset_files(ctx: &Context, base_ref: &str) -> Result<Vec<PathBuf>> {
    let workspace_root = ctx.workspace_root();
    let changed_files = ctx.git.changed_files(base_ref)?;

    let changeset_files: Vec<_> = changed_files
        .into_iter()
        .filter(|f| f.contains("/changesets/") && f.ends_with(".md"))
        .map(|f| workspace_root.join(f))
        .filter(|p| p.exists())
        .collect();

    Ok(changeset_files)
}

fn map_changesets_to_crates(
    changeset_files: &[PathBuf],
    changed_crates: &[String],
) -> HashMap<String, Vec<PathBuf>> {
    let mut result: HashMap<String, Vec<PathBuf>> = HashMap::new();

    let crate_paths = get_crate_paths(changed_crates);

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

fn get_crate_paths(crate_names: &[String]) -> Vec<(String, PathBuf)> {
    let Ok(metadata) = MetadataCommand::new().exec() else {
        return Vec::new();
    };

    let crate_set: HashSet<_> = crate_names.iter().collect();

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
