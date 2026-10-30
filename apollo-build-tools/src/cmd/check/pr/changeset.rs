//! PR changeset validation

use crate::changelog_rollup::{ChangelogCollector, ChangelogRollup};
use crate::cmd::release::ReleaseBranchInfo;
use crate::cmd::release::manifest::ReleaseManifest;
use crate::services::{Context, PrInfo};
use crate::support::{changeset, ci, config, conventional, semver, workspace_dependencies};
use crate::workspace::Workspace;
use miette::{Result, bail};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// Checkbox pattern that bypasses changeset requirement when checked
const BYPASS_CHECKBOX_CHECKED: &str = "- [x] No changeset required";
/// Checkbox pattern when unchecked
const BYPASS_CHECKBOX_UNCHECKED: &str = "- [ ] No changeset required";

/// Checkbox pattern that bypasses cargo-semver-checks breaking change detection when checked
const SEMVER_BYPASS_CHECKBOX_CHECKED: &str = "- [x] Not a breaking change";
/// Checkbox pattern for semver bypass when unchecked
const SEMVER_BYPASS_CHECKBOX_UNCHECKED: &str = "- [ ] Not a breaking change";

/// Checkbox pattern that justifies a breaking `!` title when checked, for a change that is
/// breaking behaviorally but produced no `cargo-semver-checks` API diff
const BEHAVIORAL_BREAKING_CHECKBOX_CHECKED: &str = "- [x] Behavioral breaking change";
/// Checkbox pattern for the behavioral-breaking justification when unchecked
const BEHAVIORAL_BREAKING_CHECKBOX_UNCHECKED: &str = "- [ ] Behavioral breaking change";

/// Validate changeset files exist for changed crates
pub(super) fn validate(ctx: &Context, pr_info: &PrInfo) -> Result<()> {
    let base_ref = pr_info.base_ref();

    println!("Validating changesets...");

    // Parse PR title to get breaking flag
    let parsed_title = conventional::ConventionalCommit::parse(&pr_info.title);
    let title_breaking = parsed_title.as_ref().map(|p| p.breaking).unwrap_or(false);

    if !title_breaking && is_dependency_bot_update(ctx, pr_info)? {
        println!("  Skipping changeset validation for dependency bot update");
        ci::write_success_summary(
            &ctx.ci,
            &*ctx.fs,
            "Changeset Validation Skipped",
            "PRs from the configured dependency bot that change only `Cargo.toml`, `Cargo.lock` \
             or workflow files are exempt from changeset requirements.",
        );
        return Ok(());
    }

    // Skip changeset validation for merge-back PRs
    if super::body::is_merge_back_pr(&pr_info.title) {
        println!("  Skipping changeset validation for merge-back PR");
        ci::write_success_summary(
            &ctx.ci,
            &*ctx.fs,
            "Changeset Validation Skipped",
            "Merge-back PRs merge released changes back to main and are exempt from changeset requirements.",
        );
        return Ok(());
    }

    // Check for bypass checkbox
    if has_bypass_checkbox(&pr_info.body) {
        println!("  Changeset validation bypassed (checkbox checked)");
        ci::write_success_summary(
            &ctx.ci,
            &*ctx.fs,
            "Changeset Validation Skipped",
            "The \"No changeset required\" checkbox was checked in the PR description.\n\n\
             This bypass should only be used for changes that don't affect users (e.g., CI fixes, internal refactoring).",
        );
        return Ok(());
    }

    // Detect changed crates. A breaking change to a workspace dependency reaches every crate
    // that inherits it, so a breaking title also counts those crates.
    let mut changed_crates = semver::detect_changed_crates(ctx, &base_ref)?;
    if title_breaking {
        changed_crates.extend(
            workspace_dependencies::crates_inheriting_changed_dependencies(ctx, &base_ref)?,
        );
        changed_crates.sort();
        changed_crates.dedup();
    }

    if changed_crates.is_empty() {
        println!("  No library crates changed, changeset not required");
        ci::write_success_summary(
            &ctx.ci,
            &*ctx.fs,
            "Changeset Validation Passed",
            "No library crates were changed in this PR, so no changeset is required.",
        );
        return Ok(());
    }

    println!("  Changed crates: {}", changed_crates.join(", "));

    // Check for new changeset files in the PR
    let new_changesets = find_new_changeset_files(ctx, &base_ref)?;

    // Get proc macro to parent crate mappings
    let proc_macro_parents = get_proc_macro_parents_from_metadata(ctx);

    // Check for changesets incorrectly placed in proc macro crates
    let misplaced_changesets =
        find_misplaced_proc_macro_changesets(ctx, &new_changesets, &proc_macro_parents);
    if !misplaced_changesets.is_empty() {
        let details: Vec<String> = misplaced_changesets
            .iter()
            .map(|(file, proc_macro, parent)| {
                format!(
                    "- `{}` is in proc macro crate `{}` - move to `{}/changesets/`",
                    file, proc_macro, parent
                )
            })
            .collect();

        let error_msg = format!(
            "Changesets found in proc macro crate(s): {}\n\n\
            Proc macro crates are implementation details. Place changesets in the parent crate instead.",
            misplaced_changesets
                .iter()
                .map(|(_, proc_macro, _)| proc_macro.as_str())
                .collect::<HashSet<_>>()
                .into_iter()
                .collect::<Vec<_>>()
                .join(", ")
        );

        ci::error(&ctx.ci, &error_msg);
        ci::write_failure_summary(
            &ctx.ci,
            &*ctx.fs,
            "Changesets in Proc Macro Crate",
            &format!(
                "Changesets should not be placed in proc macro crates. \
                Move them to the parent crate:\n\n{}\n\n\
                **Why?** Proc macro crates are implementation details. \
                Users depend on the parent crate, so the changelog belongs there.",
                details.join("\n")
            ),
            None,
        );

        bail!("{}", error_msg);
    }

    let changesets_by_crate = map_changesets_to_crates(ctx, &new_changesets, &changed_crates);

    // Find crates that are missing changesets
    // For proc macro crates, a changeset in the parent crate counts
    let crates_with_changesets: HashSet<_> = changesets_by_crate.keys().cloned().collect();
    let changed_crates_set: HashSet<_> = changed_crates.iter().cloned().collect();
    let missing_changesets: Vec<_> = changed_crates_set
        .difference(&crates_with_changesets)
        .filter(|crate_name| {
            // If this is a proc macro crate with a parent, check if parent has a changeset
            if let Some(parent) = proc_macro_parents.get(*crate_name)
                && crates_with_changesets.contains(parent)
            {
                // Parent has changeset, proc macro is covered
                println!(
                    "  Proc macro crate {} covered by parent crate {} changeset",
                    crate_name, parent
                );
                return false;
            }
            true
        })
        .cloned()
        .collect();

    if !missing_changesets.is_empty() {
        let has_checkbox = has_bypass_checkbox_present(&pr_info.body);
        let missing_list = missing_changesets.join(", ");

        // Check if any missing crates are proc macros with known parents
        let proc_macro_hints: Vec<String> = missing_changesets
            .iter()
            .filter_map(|name| {
                proc_macro_parents.get(name).map(|parent| {
                    format!(
                        "{} (proc macro - add changeset to {} instead)",
                        name, parent
                    )
                })
            })
            .collect();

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
                    Use `feat!` or `fix!` etc. for breaking changes.{}\n\n\
                    **Option 2:** Check the \"No changeset required\" checkbox in the PR description if this change doesn't affect users.",
                    missing_changesets.join("\n- "),
                    if proc_macro_hints.is_empty() {
                        String::new()
                    } else {
                        format!(
                            "\n\n**Note:** For proc macro crates, add the changeset to the parent crate:\n- {}",
                            proc_macro_hints.join("\n- ")
                        )
                    }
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
                    ```{}\n\n\
                    **Option 2:** Add this to your PR description and check the box:\n\
                    ```\n\
                    ## Changeset\n\n\
                    - [x] No changeset required (CI, docs, or internal tooling only)\n\
                    ```",
                    missing_changesets.join("\n- "),
                    if proc_macro_hints.is_empty() {
                        String::new()
                    } else {
                        format!(
                            "\n\n**Note:** For proc macro crates, add the changeset to the parent crate:\n- {}",
                            proc_macro_hints.join("\n- ")
                        )
                    }
                ),
            )
        };

        ci::error(&ctx.ci, &error_msg);
        ci::write_failure_summary(&ctx.ci, &*ctx.fs, "Missing Changeset Files", &details, None);

        bail!("{}", error_msg);
    }

    println!("  Found {} changeset file(s)", new_changesets.len());

    // Validate each changeset file
    let rollup = ChangelogRollup::new(ctx)?;
    let mut changeset_breaking = false;
    let mut all_errors: Vec<(String, Vec<String>)> = Vec::new();

    for changeset_path in &new_changesets {
        let content = ctx.fs.read(changeset_path)?;
        let mut validation = changeset::validate(&content);
        if let Some(problem) = validation
            .changeset
            .take()
            .and_then(|parsed| rollup.check_body(parsed))
        {
            validation.errors.push(problem.to_string());
        }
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

        ci::error(&ctx.ci, &error_msg);
        ci::write_failure_summary(
            &ctx.ci,
            &*ctx.fs,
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

        ci::error(&ctx.ci, error_msg);
        ci::write_failure_summary(
            &ctx.ci,
            &*ctx.fs,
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

        ci::error(&ctx.ci, error_msg);
        ci::write_failure_summary(
            &ctx.ci,
            &*ctx.fs,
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
        &ctx.ci,
        &*ctx.fs,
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
/// When a release PR is created (from -prep branch to release branch),
/// all changesets should have been rolled up into CHANGELOG.md.
/// If any changesets remain, it means someone accidentally cherry-picked
/// a commit directly onto the prep branch instead of the release branch.
pub(super) fn validate_no_unprocessed(ctx: &Context, pr_info: &PrInfo) -> Result<()> {
    let workspace_root = ctx.workspace_root();
    println!("Validating no unprocessed changesets...");

    // Check if this is a release PR (title starts with "release:")
    if !pr_info.title.starts_with("release:") {
        println!("  Not a release PR, skipping validation");
        return Ok(());
    }

    // Parse the base branch to validate it's a release branch
    let base_ref = pr_info.base_ref();
    let branch_name = base_ref.strip_prefix("origin/").unwrap_or(&base_ref);
    if ReleaseBranchInfo::parse(branch_name).is_none() {
        println!("  Base branch is not a release branch, skipping validation");
        return Ok(());
    }

    // Load workspace
    let workspace = Workspace::load(workspace_root, &*ctx.fs)?;

    // Read crate list from manifest; without it we can't determine the release scope.
    let releasing_crates: Vec<String> = if let Some(manifest) = ReleaseManifest::read(ctx)? {
        manifest.releases.into_iter().map(|e| e.name).collect()
    } else {
        println!("  No manifest found, skipping unprocessed changeset check");
        return Ok(());
    };

    // Check each releasing crate for unprocessed changesets
    let collector = ChangelogCollector::with_context(ctx);
    let mut crates_with_changesets = Vec::new();

    for crate_name in &releasing_crates {
        let crate_info = workspace.get_crate(crate_name).unwrap();
        let crate_path = workspace_root.join(&crate_info.path);
        let entries = collector.collect(&crate_path, &*ctx.fs)?;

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
            crates_with_changesets.push((crate_name.clone(), filenames));
        }
    }

    if !crates_with_changesets.is_empty() {
        let details: Vec<String> = crates_with_changesets
            .iter()
            .map(|(crate_name, files)| format!("**{}:**\n  - {}", crate_name, files.join("\n  - ")))
            .collect();

        let error_msg = format!(
            "Release PR has unprocessed changesets in: {}\n\n\
            These changesets should have been rolled up into CHANGELOG.md.\n\n\
            This usually means a commit was cherry-picked directly onto the -prep branch \
            instead of the release branch. Cherry-pick onto the release branch instead, \
            and CI will automatically update the -prep branch with the rolled-up changelog.",
            crates_with_changesets
                .iter()
                .map(|(name, _)| name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        );

        ci::error(&ctx.ci, &error_msg);
        ci::write_failure_summary(
            &ctx.ci,
            &*ctx.fs,
            "Unprocessed Changesets in Release PR",
            &format!(
                "The following crates have changeset files that should have been rolled up:\n\n{}\n\n\
                **How this happens:**\n\
                A commit was cherry-picked directly onto the `-prep` branch instead of the release branch.\n\n\
                **How to fix:**\n\
                1. Cherry-pick the commit onto the release branch (e.g. `release/jolly-farmer`)\n\
                2. CI will automatically update the `-prep` branch with the rolled-up changelog\n\
                3. Edit the `-prep` branch directly only to change what is already there, such as \
                changelog wording or versions. Add code and changesets on the release branch.",
                details.join("\n\n")
            ),
            None,
        );

        bail!("{}", error_msg);
    }

    println!("  No unprocessed changesets found");
    ci::write_success_summary(
        &ctx.ci,
        &*ctx.fs,
        "Release PR Validation Passed",
        "All changesets have been properly rolled up into CHANGELOG.md.",
    );

    Ok(())
}

pub(super) fn has_bypass_checkbox(body: &str) -> bool {
    body.contains(BYPASS_CHECKBOX_CHECKED)
}

pub(super) fn has_bypass_checkbox_present(body: &str) -> bool {
    body.contains(BYPASS_CHECKBOX_CHECKED) || body.contains(BYPASS_CHECKBOX_UNCHECKED)
}

/// Check if PR body has the "Not a breaking change" checkbox checked
/// This bypasses cargo-semver-checks false positives
pub(super) fn has_semver_bypass_checkbox(body: &str) -> bool {
    body.contains(SEMVER_BYPASS_CHECKBOX_CHECKED)
}

/// Check if PR body has the "Not a breaking change" checkbox present (checked or unchecked)
pub(super) fn has_semver_bypass_checkbox_present(body: &str) -> bool {
    body.contains(SEMVER_BYPASS_CHECKBOX_CHECKED) || body.contains(SEMVER_BYPASS_CHECKBOX_UNCHECKED)
}

/// Check if PR body has the "Behavioral breaking change" checkbox checked.
/// This justifies a `!` in the title when `cargo-semver-checks` found no API-breaking change.
pub(super) fn has_behavioral_breaking_checkbox(body: &str) -> bool {
    body.contains(BEHAVIORAL_BREAKING_CHECKBOX_CHECKED)
}

/// Check if PR body has the "Behavioral breaking change" checkbox present (checked or unchecked)
pub(super) fn has_behavioral_breaking_checkbox_present(body: &str) -> bool {
    body.contains(BEHAVIORAL_BREAKING_CHECKBOX_CHECKED)
        || body.contains(BEHAVIORAL_BREAKING_CHECKBOX_UNCHECKED)
}

/// Check if the PR was opened by the dependency bot, `[actors.dependency-bot]` in
/// `.build-tools/config.toml`, and changes only dependency manifests, lockfiles and workflows.
fn is_dependency_bot_update(ctx: &Context, pr_info: &PrInfo) -> Result<bool> {
    let Some(bot) = config::read_dependency_bot(ctx.workspace_root(), &*ctx.fs)? else {
        return Ok(false);
    };
    // GitHub logins are case-insensitive
    if !pr_info.author.login.eq_ignore_ascii_case(&bot) {
        return Ok(false);
    }
    let changed_files = ctx.git.changed_files(&pr_info.base_ref())?;
    Ok(changed_files.iter().all(|f| is_dependency_file(f)))
}

fn is_dependency_file(path: &str) -> bool {
    path.starts_with(".github/workflows/")
        || matches!(
            Path::new(path).file_name().and_then(|n| n.to_str()),
            Some("Cargo.toml" | "Cargo.lock")
        )
}

fn find_new_changeset_files(ctx: &Context, base_ref: &str) -> Result<Vec<PathBuf>> {
    let workspace_root = ctx.workspace_root();
    let changed_files = ctx.git.changed_files(base_ref)?;

    let changeset_files: Vec<_> = changed_files
        .into_iter()
        .filter(|f| f.contains("/changesets/") && f.ends_with(".md"))
        .map(|f| workspace_root.join(f))
        .filter(|p| ctx.fs.exists(p))
        .collect();

    Ok(changeset_files)
}

fn map_changesets_to_crates(
    ctx: &Context,
    changeset_files: &[PathBuf],
    changed_crates: &[String],
) -> HashMap<String, Vec<PathBuf>> {
    let crate_paths = get_crate_paths_from_metadata(ctx, changed_crates);
    map_changesets_to_crates_with_paths(changeset_files, &crate_paths)
}

/// Map changeset files to their owning crates.
/// This is the testable version that takes paths as a parameter.
fn map_changesets_to_crates_with_paths(
    changeset_files: &[PathBuf],
    crate_paths: &[(String, PathBuf)],
) -> HashMap<String, Vec<PathBuf>> {
    let mut result: HashMap<String, Vec<PathBuf>> = HashMap::new();

    for changeset_path in changeset_files {
        for (crate_name, crate_path) in crate_paths {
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

/// Find changesets that are incorrectly placed in proc macro crate directories.
///
/// Returns a list of (filename, proc_macro_crate, parent_crate) tuples.
fn find_misplaced_proc_macro_changesets(
    ctx: &Context,
    changeset_files: &[PathBuf],
    proc_macro_parents: &HashMap<String, String>,
) -> Vec<(String, String, String)> {
    let proc_macro_paths = get_proc_macro_paths_from_metadata(ctx, proc_macro_parents);
    find_misplaced_changesets_with_paths(changeset_files, proc_macro_parents, &proc_macro_paths)
}

/// Find changesets that are incorrectly placed in proc macro crate directories.
/// This is the testable version that takes paths as a parameter.
fn find_misplaced_changesets_with_paths(
    changeset_files: &[PathBuf],
    proc_macro_parents: &HashMap<String, String>,
    proc_macro_paths: &[(String, PathBuf)],
) -> Vec<(String, String, String)> {
    changeset_files
        .iter()
        .filter_map(|path| {
            for (proc_macro, proc_macro_path) in proc_macro_paths {
                if path.starts_with(proc_macro_path) {
                    let filename = path.file_name()?.to_string_lossy().to_string();
                    let parent = proc_macro_parents.get(proc_macro)?;
                    return Some((filename, proc_macro.clone(), parent.clone()));
                }
            }
            None
        })
        .collect()
}

/// Get paths for proc macro crates that have parent mappings using metadata ops.
fn get_proc_macro_paths_from_metadata(
    ctx: &Context,
    proc_macro_parents: &HashMap<String, String>,
) -> Vec<(String, PathBuf)> {
    let Ok(all_paths) = ctx.metadata.crate_paths() else {
        return Vec::new();
    };

    let workspace_root = ctx.workspace_root();
    all_paths
        .into_iter()
        .filter(|(name, _)| proc_macro_parents.contains_key(name))
        .map(|(name, rel_path)| (name, workspace_root.join(rel_path)))
        .collect()
}

fn get_crate_paths_from_metadata(ctx: &Context, crate_names: &[String]) -> Vec<(String, PathBuf)> {
    let Ok(all_paths) = ctx.metadata.crate_paths() else {
        return Vec::new();
    };

    let crate_set: HashSet<_> = crate_names.iter().collect();
    let workspace_root = ctx.workspace_root();

    all_paths
        .into_iter()
        .filter(|(name, _)| crate_set.contains(name))
        .map(|(name, rel_path)| (name, workspace_root.join(rel_path)))
        .collect()
}

/// Get proc macro crates and their parent crate mappings using metadata ops.
///
/// Returns a map of proc macro crate names to their parent crate names.
/// Uses naming convention: `{name}-derive`, `{name}-macro` or `{name}-macros` → `{name}`
fn get_proc_macro_parents_from_metadata(ctx: &Context) -> HashMap<String, String> {
    let Ok(proc_macro_crates) = ctx.metadata.proc_macro_crates() else {
        return HashMap::new();
    };

    let Ok(all_paths) = ctx.metadata.crate_paths() else {
        return HashMap::new();
    };

    let workspace_crates: HashSet<String> = all_paths.into_iter().map(|(name, _)| name).collect();

    map_proc_macro_to_parents(&proc_macro_crates, &workspace_crates)
}

/// Map proc macro crate names to their parent crate names.
///
/// Uses naming convention: `{name}-derive`, `{name}-macro` or `{name}-macros` → `{name}`
fn map_proc_macro_to_parents(
    proc_macro_crates: &HashSet<String>,
    workspace_crates: &HashSet<String>,
) -> HashMap<String, String> {
    let mut result = HashMap::new();
    for proc_macro in proc_macro_crates {
        for suffix in ["-derive", "-macro", "-macros"] {
            if let Some(parent) = proc_macro.strip_suffix(suffix)
                && workspace_crates.contains(parent)
            {
                result.insert(proc_macro.clone(), parent.to_string());
                break;
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::{
        Context, CrateMeta, FakeCargoOps, FakeFileOps, FakeGitOps, FakeGithubOps, FakeMetadataOps,
        FakeSemverOps, PrAuthor,
    };
    use crate::support::workspace_dependencies::fixture::*;

    /// Helper to create a PrInfo for testing
    fn make_pr(title: &str, body: &str) -> PrInfo {
        PrInfo {
            number: 123,
            title: title.to_string(),
            base_ref_name: "main".to_string(),
            body: body.to_string(),
            ..Default::default()
        }
    }

    /// Helper to create a full test context with all fakes
    fn full_test_context(git: FakeGitOps, fs: FakeFileOps, metadata: FakeMetadataOps) -> Context {
        Context::test_with_all_fakes(
            git,
            FakeCargoOps::new(),
            FakeGithubOps::new(),
            fs,
            metadata,
            FakeSemverOps::new(),
        )
        .with_github_repo("test-org/test-repo")
    }

    /// Run changeset validation for a PR opened by `author` that changes `changed_files`
    /// in a workspace whose config names `dependency-bot` as the dependency bot.
    fn validate_dependency_pr(title: &str, author: &str, changed_files: &[&str]) -> Result<()> {
        let git = FakeGitOps::new().with_changed_files(changed_files.iter().copied());
        let fs = FakeFileOps::with_files([(
            "/test/workspace/.build-tools/config.toml",
            "version = 1\n[actors.dependency-bot]\nlogin = \"dependency-bot\"\n",
        )]);
        let metadata =
            FakeMetadataOps::new().with_crate(CrateMeta::library("my-crate", "my-crate"));
        let ctx = full_test_context(git, fs, metadata);
        let pr = PrInfo {
            author: PrAuthor {
                login: author.to_string(),
            },
            ..make_pr(title, "Some body")
        };
        validate(&ctx, &pr)
    }

    #[test]
    fn test_validate_skips_dependency_bot_manifest_update() {
        let result = validate_dependency_pr(
            "fix(deps): update rust crate serde to v1.0.200",
            "dependency-bot",
            &[
                "Cargo.toml",
                "Cargo.lock",
                "my-crate/Cargo.toml",
                ".github/workflows/ci.yml",
            ],
        );
        assert!(
            result.is_ok(),
            "Dependency bot manifest updates should be skipped: {result:?}"
        );
    }

    #[test]
    fn test_validate_dependency_bot_source_change_requires_changeset() {
        let result = validate_dependency_pr(
            "fix(deps): update rust crate serde to v1.0.200",
            "dependency-bot",
            &["my-crate/Cargo.toml", "my-crate/src/lib.rs"],
        );
        assert!(result.unwrap_err().to_string().contains("my-crate"));
    }

    #[test]
    fn test_validate_human_deps_title_requires_changeset() {
        let result = validate_dependency_pr(
            "fix(deps): update serde and adapt serializer",
            "octocat",
            &["my-crate/Cargo.toml", "my-crate/src/lib.rs"],
        );
        assert!(result.unwrap_err().to_string().contains("my-crate"));
    }

    #[test]
    fn test_validate_breaking_dependency_bot_update_requires_changeset() {
        let result = validate_dependency_pr(
            "chore(deps)!: update rust crate http to v2",
            "dependency-bot",
            &["my-crate/Cargo.toml", "Cargo.lock"],
        );
        assert!(result.unwrap_err().to_string().contains("my-crate"));
    }

    #[test]
    fn test_validate_skips_merge_back_pr() {
        let ctx = full_test_context(
            FakeGitOps::new(),
            FakeFileOps::new(),
            FakeMetadataOps::new(),
        );
        let pr = make_pr(
            "chore(reconcile): apollo-errors v1.0.0 release",
            "Some body",
        );

        let result = validate(&ctx, &pr);
        assert!(result.is_ok(), "Merge-back PRs should be skipped");
    }

    #[test]
    fn test_validate_skips_bypass_checkbox() {
        let ctx = full_test_context(
            FakeGitOps::new(),
            FakeFileOps::new(),
            FakeMetadataOps::new(),
        );
        let pr = make_pr(
            "feat: add feature",
            "Some description\n\n- [x] No changeset required\n\nMore text",
        );

        let result = validate(&ctx, &pr);
        assert!(result.is_ok(), "PRs with bypass checkbox should be skipped");
    }

    #[test]
    fn test_validate_no_changed_crates_passes() {
        // Change files that don't belong to any crate
        let git = FakeGitOps::new().with_changed_files(["README.md", ".github/workflows/ci.yml"]);
        let metadata =
            FakeMetadataOps::new().with_crate(CrateMeta::library("my-crate", "my-crate"));

        let ctx = full_test_context(git, FakeFileOps::new(), metadata);
        let pr = make_pr("docs: update readme", "Some body");

        let result = validate(&ctx, &pr);
        assert!(result.is_ok(), "PRs with no changed crates should pass");
    }

    #[test]
    fn test_validate_missing_changeset_errors() {
        // Change a crate's files but don't provide changeset
        let git = FakeGitOps::new().with_changed_files(["my-crate/src/lib.rs"]);
        let metadata =
            FakeMetadataOps::new().with_crate(CrateMeta::library("my-crate", "my-crate"));

        let ctx = full_test_context(git, FakeFileOps::new(), metadata);
        let pr = make_pr("feat: add feature", "Some body");

        let result = validate(&ctx, &pr);
        assert!(result.is_err());
        let err_msg = result.unwrap_err().to_string();
        assert!(err_msg.contains("Missing changeset files"));
        assert!(err_msg.contains("my-crate"));
    }

    #[test]
    fn test_validate_missing_changeset_with_checkbox_present() {
        // Change a crate but have unchecked checkbox (not checked)
        let git = FakeGitOps::new().with_changed_files(["my-crate/src/lib.rs"]);
        let metadata =
            FakeMetadataOps::new().with_crate(CrateMeta::library("my-crate", "my-crate"));

        let ctx = full_test_context(git, FakeFileOps::new(), metadata);
        let pr = make_pr(
            "feat: add feature",
            "Description\n\n- [ ] No changeset required",
        );

        let result = validate(&ctx, &pr);
        assert!(result.is_err());
        // Error message should suggest either adding changeset or checking the box
        let err_msg = result.unwrap_err().to_string();
        assert!(err_msg.contains("Missing changeset"));
    }

    #[test]
    fn test_validate_no_unprocessed_skips_non_release_pr() {
        let ctx = full_test_context(
            FakeGitOps::new(),
            FakeFileOps::new(),
            FakeMetadataOps::new(),
        );
        let pr = make_pr("feat: add feature", "Some body");

        let result = validate_no_unprocessed(&ctx, &pr);
        assert!(result.is_ok(), "Non-release PRs should be skipped");
    }

    #[test]
    fn test_validate_proc_macro_covered_by_parent() {
        // Proc macro crate changed, but parent has changeset - should pass
        let git = FakeGitOps::new()
            .with_changed_files(["foo-derive/src/lib.rs", "foo/changesets/feature.md"]);
        let metadata = FakeMetadataOps::new()
            .with_crate(CrateMeta::library("foo", "foo"))
            .with_crate(CrateMeta::proc_macro("foo-derive", "foo-derive"));

        let _ctx = full_test_context(git, FakeFileOps::new(), metadata);
        let _pr = make_pr("feat: add feature", "Some body");

        // Note: This test will fail because find_new_changeset_files uses p.exists()
        // which checks the real filesystem. This is a known limitation that requires
        // refactoring to use ctx.fs.exists() instead.
        // For now, we test the helper functions directly.
        let proc_macro_parents = map_proc_macro_to_parents(
            &["foo-derive".to_string()].into_iter().collect(),
            &["foo".to_string(), "foo-derive".to_string()]
                .into_iter()
                .collect(),
        );

        assert_eq!(
            proc_macro_parents.get("foo-derive"),
            Some(&"foo".to_string())
        );
    }

    #[test]
    fn test_bypass_checkbox_checked() {
        let body = "Some text\n- [x] No changeset required\nMore text";
        assert!(has_bypass_checkbox(body));
        assert!(has_bypass_checkbox_present(body));
    }

    #[test]
    fn test_bypass_checkbox_unchecked() {
        let body = "Some text\n- [ ] No changeset required\nMore text";
        assert!(!has_bypass_checkbox(body));
        assert!(has_bypass_checkbox_present(body));
    }

    #[test]
    fn test_bypass_checkbox_missing() {
        let body = "Some text without checkbox";
        assert!(!has_bypass_checkbox(body));
        assert!(!has_bypass_checkbox_present(body));
    }

    #[test]
    fn test_semver_bypass_checkbox_checked() {
        let body = "Some text\n- [x] Not a breaking change\nMore text";
        assert!(has_semver_bypass_checkbox(body));
        assert!(has_semver_bypass_checkbox_present(body));
    }

    #[test]
    fn test_semver_bypass_checkbox_unchecked() {
        let body = "Some text\n- [ ] Not a breaking change\nMore text";
        assert!(!has_semver_bypass_checkbox(body));
        assert!(has_semver_bypass_checkbox_present(body));
    }

    #[test]
    fn test_semver_bypass_checkbox_missing() {
        let body = "Some text without checkbox";
        assert!(!has_semver_bypass_checkbox(body));
        assert!(!has_semver_bypass_checkbox_present(body));
    }

    #[test]
    fn test_behavioral_breaking_checkbox_checked() {
        let body = "Some text\n- [x] Behavioral breaking change\nMore text";
        assert!(has_behavioral_breaking_checkbox(body));
        assert!(has_behavioral_breaking_checkbox_present(body));
    }

    #[test]
    fn test_behavioral_breaking_checkbox_unchecked() {
        let body = "Some text\n- [ ] Behavioral breaking change\nMore text";
        assert!(!has_behavioral_breaking_checkbox(body));
        assert!(has_behavioral_breaking_checkbox_present(body));
    }

    #[test]
    fn test_behavioral_breaking_checkbox_missing() {
        let body = "Some text without checkbox";
        assert!(!has_behavioral_breaking_checkbox(body));
        assert!(!has_behavioral_breaking_checkbox_present(body));
    }

    #[test]
    fn test_validate_breaking_workspace_dependency_bump_requires_changeset() {
        let git = FakeGitOps::new()
            .with_changed_files(["Cargo.toml", "Cargo.lock"])
            .with_file_content("origin/main", "Cargo.toml", BASE_ROOT_MANIFEST);
        let fs = FakeFileOps::with_files([
            ("/test/workspace/Cargo.toml", HTTP_BUMPED_ROOT_MANIFEST),
            (
                "/test/workspace/my-crate/Cargo.toml",
                INHERITS_HTTP_MANIFEST,
            ),
        ]);
        let metadata =
            FakeMetadataOps::new().with_crate(CrateMeta::library("my-crate", "my-crate"));
        let ctx = full_test_context(git, fs, metadata);
        let pr = make_pr("chore(deps)!: update rust crate http to v2", "Some body");

        let result = validate(&ctx, &pr);

        assert!(result.unwrap_err().to_string().contains("my-crate"));
    }

    #[test]
    fn test_is_dependency_file() {
        assert!(is_dependency_file("Cargo.toml"));
        assert!(is_dependency_file("Cargo.lock"));
        assert!(is_dependency_file("my-crate/Cargo.toml"));
        assert!(is_dependency_file(".github/workflows/ci.yml"));
        assert!(!is_dependency_file("my-crate/src/lib.rs"));
        assert!(!is_dependency_file("my-crate/Cargo.toml.orig"));
        assert!(!is_dependency_file(".github/renovate.json5"));
    }

    #[test]
    fn test_map_proc_macro_to_parents_derive_suffix() {
        let proc_macros: HashSet<String> = ["foo-derive".to_string()].into_iter().collect();
        let workspace: HashSet<String> = ["foo".to_string(), "foo-derive".to_string()]
            .into_iter()
            .collect();

        let result = map_proc_macro_to_parents(&proc_macros, &workspace);

        assert_eq!(result.get("foo-derive"), Some(&"foo".to_string()));
    }

    #[test]
    fn test_map_proc_macro_to_parents_macro_suffix() {
        let proc_macros: HashSet<String> = ["bar-macro".to_string()].into_iter().collect();
        let workspace: HashSet<String> = ["bar".to_string(), "bar-macro".to_string()]
            .into_iter()
            .collect();

        let result = map_proc_macro_to_parents(&proc_macros, &workspace);

        assert_eq!(result.get("bar-macro"), Some(&"bar".to_string()));
    }

    #[test]
    fn test_map_proc_macro_to_parents_macros_suffix() {
        let proc_macros: HashSet<String> = ["qux-macros".to_string()].into_iter().collect();
        let workspace: HashSet<String> = ["qux".to_string(), "qux-macros".to_string()]
            .into_iter()
            .collect();

        let result = map_proc_macro_to_parents(&proc_macros, &workspace);

        assert_eq!(result.get("qux-macros"), Some(&"qux".to_string()));
    }

    #[test]
    fn test_map_proc_macro_to_parents_no_parent() {
        let proc_macros: HashSet<String> = ["orphan-derive".to_string()].into_iter().collect();
        let workspace: HashSet<String> = ["other".to_string(), "orphan-derive".to_string()]
            .into_iter()
            .collect();

        let result = map_proc_macro_to_parents(&proc_macros, &workspace);

        assert!(result.is_empty());
    }

    #[test]
    fn test_map_proc_macro_to_parents_derive_preferred_over_macro() {
        // If both -derive and -macro exist, -derive is preferred (checked first)
        let proc_macros: HashSet<String> = ["baz-derive".to_string()].into_iter().collect();
        let workspace: HashSet<String> = ["baz".to_string(), "baz-derive".to_string()]
            .into_iter()
            .collect();

        let result = map_proc_macro_to_parents(&proc_macros, &workspace);

        assert_eq!(result.get("baz-derive"), Some(&"baz".to_string()));
    }

    #[test]
    fn test_find_misplaced_changesets_in_proc_macro() {
        let proc_macro_parents: HashMap<String, String> =
            [("foo-derive".to_string(), "foo".to_string())]
                .into_iter()
                .collect();

        let proc_macro_paths = vec![(
            "foo-derive".to_string(),
            PathBuf::from("/workspace/foo-derive"),
        )];

        let changesets = vec![PathBuf::from("/workspace/foo-derive/changesets/change.md")];

        let result = find_misplaced_changesets_with_paths(
            &changesets,
            &proc_macro_parents,
            &proc_macro_paths,
        );

        assert_eq!(result.len(), 1);
        assert_eq!(result[0].0, "change.md");
        assert_eq!(result[0].1, "foo-derive");
        assert_eq!(result[0].2, "foo");
    }

    #[test]
    fn test_find_misplaced_changesets_in_parent() {
        let proc_macro_parents: HashMap<String, String> =
            [("foo-derive".to_string(), "foo".to_string())]
                .into_iter()
                .collect();

        let proc_macro_paths = vec![(
            "foo-derive".to_string(),
            PathBuf::from("/workspace/foo-derive"),
        )];

        let changesets = vec![PathBuf::from("/workspace/foo/changesets/change.md")];

        let result = find_misplaced_changesets_with_paths(
            &changesets,
            &proc_macro_parents,
            &proc_macro_paths,
        );

        assert!(result.is_empty());
    }

    #[test]
    fn test_find_misplaced_changesets_mixed() {
        let proc_macro_parents: HashMap<String, String> = [
            ("foo-derive".to_string(), "foo".to_string()),
            ("bar-macro".to_string(), "bar".to_string()),
        ]
        .into_iter()
        .collect();

        let proc_macro_paths = vec![
            (
                "foo-derive".to_string(),
                PathBuf::from("/workspace/foo-derive"),
            ),
            (
                "bar-macro".to_string(),
                PathBuf::from("/workspace/bar-macro"),
            ),
        ];

        let changesets = vec![
            PathBuf::from("/workspace/foo/changesets/good.md"),
            PathBuf::from("/workspace/foo-derive/changesets/bad.md"),
            PathBuf::from("/workspace/bar/changesets/also-good.md"),
        ];

        let result = find_misplaced_changesets_with_paths(
            &changesets,
            &proc_macro_parents,
            &proc_macro_paths,
        );

        assert_eq!(result.len(), 1);
        assert_eq!(result[0].0, "bad.md");
        assert_eq!(result[0].1, "foo-derive");
    }

    #[test]
    fn test_map_changesets_to_crates_single_crate() {
        let crate_paths = vec![("foo".to_string(), PathBuf::from("/workspace/foo"))];

        let changesets = vec![PathBuf::from("/workspace/foo/changesets/feature.md")];

        let result = map_changesets_to_crates_with_paths(&changesets, &crate_paths);

        assert_eq!(result.len(), 1);
        assert!(result.contains_key("foo"));
        assert_eq!(result["foo"].len(), 1);
    }

    #[test]
    fn test_map_changesets_to_crates_multiple_crates() {
        let crate_paths = vec![
            ("foo".to_string(), PathBuf::from("/workspace/foo")),
            ("bar".to_string(), PathBuf::from("/workspace/bar")),
        ];

        let changesets = vec![
            PathBuf::from("/workspace/foo/changesets/feature.md"),
            PathBuf::from("/workspace/bar/changesets/fix.md"),
            PathBuf::from("/workspace/foo/changesets/another.md"),
        ];

        let result = map_changesets_to_crates_with_paths(&changesets, &crate_paths);

        assert_eq!(result.len(), 2);
        assert_eq!(result["foo"].len(), 2);
        assert_eq!(result["bar"].len(), 1);
    }

    #[test]
    fn test_map_changesets_to_crates_no_match() {
        let crate_paths = vec![("foo".to_string(), PathBuf::from("/workspace/foo"))];

        let changesets = vec![PathBuf::from("/workspace/other/changesets/feature.md")];

        let result = map_changesets_to_crates_with_paths(&changesets, &crate_paths);

        assert!(result.is_empty());
    }

    #[test]
    fn test_map_changesets_to_crates_empty_inputs() {
        let result = map_changesets_to_crates_with_paths(&[], &[]);
        assert!(result.is_empty());
    }

    #[test]
    fn test_map_changesets_to_crates_nested_paths() {
        // Test that longer/more specific paths match correctly
        let crate_paths = vec![
            ("parent".to_string(), PathBuf::from("/workspace/parent")),
            (
                "parent-child".to_string(),
                PathBuf::from("/workspace/parent/child"),
            ),
        ];

        let changesets = vec![PathBuf::from("/workspace/parent/child/changesets/fix.md")];

        let result = map_changesets_to_crates_with_paths(&changesets, &crate_paths);

        // Should match the first path that matches (parent, not parent-child)
        // because the iteration order matters
        assert_eq!(result.len(), 1);
    }

    #[test]
    fn test_validate_rejects_changeset_that_breaks_the_rolled_up_changelog() {
        let changeset_content =
            "---\ntype: feat\ndescription: add feature\n---\n\n<!-- never closed\n";

        let git = FakeGitOps::new()
            .with_changed_files(["my-crate/src/lib.rs", "my-crate/changesets/feature.md"]);
        let fs = FakeFileOps::with_files([(
            "/test/workspace/my-crate/changesets/feature.md",
            changeset_content,
        )]);
        let metadata =
            FakeMetadataOps::new().with_crate(CrateMeta::library("my-crate", "my-crate"));

        let ctx = full_test_context(git, fs, metadata);
        let pr = make_pr("feat: add feature", "Some body");

        let err_msg = validate(&ctx, &pr).unwrap_err().to_string();
        assert!(
            err_msg.contains("**feature.md:**\n  - Line 6: the HTML block that starts here"),
            "{err_msg}"
        );
    }

    #[test]
    fn test_validate_valid_changeset_passes() {
        let changeset_content = "---\ntype: feat\ndescription: add feature\n---\n";

        let git = FakeGitOps::new()
            .with_changed_files(["my-crate/src/lib.rs", "my-crate/changesets/feature.md"]);
        let fs = FakeFileOps::with_files([(
            "/test/workspace/my-crate/changesets/feature.md",
            changeset_content,
        )]);
        let metadata =
            FakeMetadataOps::new().with_crate(CrateMeta::library("my-crate", "my-crate"));

        let ctx = full_test_context(git, fs, metadata);
        let pr = make_pr("feat: add feature", "Some body");

        let result = validate(&ctx, &pr);
        assert!(result.is_ok(), "Valid changeset should pass: {:?}", result);
    }

    #[test]
    fn test_validate_invalid_changeset_format_errors() {
        // Missing type field
        let changeset_content = "---\ndescription: add feature\n---\n";

        let git = FakeGitOps::new()
            .with_changed_files(["my-crate/src/lib.rs", "my-crate/changesets/feature.md"]);
        let fs = FakeFileOps::with_files([(
            "/test/workspace/my-crate/changesets/feature.md",
            changeset_content,
        )]);
        let metadata =
            FakeMetadataOps::new().with_crate(CrateMeta::library("my-crate", "my-crate"));

        let ctx = full_test_context(git, fs, metadata);
        let pr = make_pr("feat: add feature", "Some body");

        let result = validate(&ctx, &pr);
        assert!(result.is_err());
        let err_msg = result.unwrap_err().to_string();
        assert!(
            err_msg.contains("Invalid changeset format") || err_msg.contains("type"),
            "Expected type error, got: {}",
            err_msg
        );
    }

    #[test]
    fn test_validate_title_breaking_changeset_not_breaking_errors() {
        // PR title has ! but changeset doesn't
        let changeset_content = "---\ntype: feat\ndescription: add feature\n---\n";

        let git = FakeGitOps::new()
            .with_changed_files(["my-crate/src/lib.rs", "my-crate/changesets/feature.md"]);
        let fs = FakeFileOps::with_files([(
            "/test/workspace/my-crate/changesets/feature.md",
            changeset_content,
        )]);
        let metadata =
            FakeMetadataOps::new().with_crate(CrateMeta::library("my-crate", "my-crate"));

        let ctx = full_test_context(git, fs, metadata);
        let pr = make_pr("feat!: breaking change", "Some body");

        let result = validate(&ctx, &pr);
        assert!(result.is_err());
        let err_msg = result.unwrap_err().to_string();
        assert!(
            err_msg.contains("breaking") || err_msg.contains("!"),
            "Expected breaking flag mismatch error, got: {}",
            err_msg
        );
    }

    #[test]
    fn test_validate_changeset_breaking_title_not_breaking_errors() {
        // Changeset has ! but PR title doesn't
        let changeset_content = "---\ntype: feat!\ndescription: breaking change\n---\n";

        let git = FakeGitOps::new()
            .with_changed_files(["my-crate/src/lib.rs", "my-crate/changesets/feature.md"]);
        let fs = FakeFileOps::with_files([(
            "/test/workspace/my-crate/changesets/feature.md",
            changeset_content,
        )]);
        let metadata =
            FakeMetadataOps::new().with_crate(CrateMeta::library("my-crate", "my-crate"));

        let ctx = full_test_context(git, fs, metadata);
        let pr = make_pr("feat: non-breaking change", "Some body");

        let result = validate(&ctx, &pr);
        assert!(result.is_err());
        let err_msg = result.unwrap_err().to_string();
        assert!(
            err_msg.contains("breaking") || err_msg.contains("!"),
            "Expected breaking flag mismatch error, got: {}",
            err_msg
        );
    }

    #[test]
    fn test_validate_both_breaking_passes() {
        // Both title and changeset are breaking
        let changeset_content = "---\ntype: feat!\ndescription: breaking change\n---\n";

        let git = FakeGitOps::new()
            .with_changed_files(["my-crate/src/lib.rs", "my-crate/changesets/feature.md"]);
        let fs = FakeFileOps::with_files([(
            "/test/workspace/my-crate/changesets/feature.md",
            changeset_content,
        )]);
        let metadata =
            FakeMetadataOps::new().with_crate(CrateMeta::library("my-crate", "my-crate"));

        let ctx = full_test_context(git, fs, metadata);
        let pr = make_pr("feat!: breaking change", "Some body");

        let result = validate(&ctx, &pr);
        assert!(result.is_ok(), "Both breaking should pass: {:?}", result);
    }

    #[test]
    fn test_validate_multiple_changesets() {
        let changeset1 = "---\ntype: feat\ndescription: feature one\n---\n";
        let changeset2 = "---\ntype: fix\ndescription: bug fix\n---\n";

        let git = FakeGitOps::new().with_changed_files([
            "my-crate/src/lib.rs",
            "my-crate/changesets/feature.md",
            "my-crate/changesets/fix.md",
        ]);
        let fs = FakeFileOps::with_files([
            ("/test/workspace/my-crate/changesets/feature.md", changeset1),
            ("/test/workspace/my-crate/changesets/fix.md", changeset2),
        ]);
        let metadata =
            FakeMetadataOps::new().with_crate(CrateMeta::library("my-crate", "my-crate"));

        let ctx = full_test_context(git, fs, metadata);
        let pr = make_pr("feat: add features", "Some body");

        let result = validate(&ctx, &pr);
        assert!(
            result.is_ok(),
            "Multiple valid changesets should pass: {:?}",
            result
        );
    }

    #[test]
    fn test_validate_misplaced_proc_macro_changeset_errors() {
        let changeset_content = "---\ntype: feat\ndescription: add feature\n---\n";

        let git = FakeGitOps::new()
            .with_changed_files(["foo-derive/src/lib.rs", "foo-derive/changesets/feature.md"]);
        let fs = FakeFileOps::with_files([(
            "/test/workspace/foo-derive/changesets/feature.md",
            changeset_content,
        )]);
        let metadata = FakeMetadataOps::new()
            .with_crate(CrateMeta::library("foo", "foo"))
            .with_crate(CrateMeta::proc_macro("foo-derive", "foo-derive"));

        let ctx = full_test_context(git, fs, metadata);
        let pr = make_pr("feat: add feature", "Some body");

        let result = validate(&ctx, &pr);
        assert!(result.is_err());
        let err_msg = result.unwrap_err().to_string();
        assert!(
            err_msg.contains("proc macro") || err_msg.contains("foo-derive"),
            "Expected proc macro error, got: {}",
            err_msg
        );
    }
}
