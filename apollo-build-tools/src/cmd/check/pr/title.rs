//! PR title validation

use super::{body, changeset};
use crate::services::{Context, PrInfo};
use crate::support::{ci, conventional, semver, workspace_dependencies};
use colored::Colorize;
use miette::{Result, bail};
use regex::Regex;
use std::collections::HashSet;
use std::path::Path;

/// Validate PR title follows conventional commit format and breaking flag matches semver
pub(super) fn validate(crate_path: &Option<String>, ctx: &Context, pr_info: &PrInfo) -> Result<()> {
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

            ci::error(&ctx.ci, &error_msg);
            ci::write_failure_summary(
                &ctx.ci,
                &*ctx.fs,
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
    validate_breaking(crate_path, ctx, &parsed, pr_info)?;

    ci::write_success_summary(
        &ctx.ci,
        &*ctx.fs,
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

/// Validate breaking flag against semver analysis
fn validate_breaking(
    crate_path: &Option<String>,
    ctx: &Context,
    parsed: &conventional::ConventionalCommit,
    pr_info: &PrInfo,
) -> Result<()> {
    // Skip validation for automated commit types that don't need scope
    if matches!(parsed.commit_type.as_str(), "release" | "merge") {
        return Ok(());
    }

    // A merge-back bumps the version of every crate in the release, whose API changes were
    // already checked on their own PRs. Checking each crate again against the base branch
    // takes minutes per crate and can exhaust a CI runner's disk.
    if body::is_merge_back_pr(&pr_info.title) {
        println!("  Skipping breaking-flag check for merge-back PR");
        return Ok(());
    }

    let base_ref = pr_info.base_ref();

    // Determine which crates to check. A scope that isn't a workspace crate, such as
    // `deps`, checks every crate the PR changed, including crates that inherit a changed
    // `[workspace.dependencies]` entry from the root manifest.
    let named_crate = match crate_path.as_ref().and_then(|p| Path::new(p).file_name()) {
        Some(name) => Some(name.to_string_lossy().to_string()),
        None => scope_crate(ctx, parsed)?,
    };
    let crates_to_check = match named_crate {
        Some(crate_name) => vec![crate_name],
        None => {
            let mut changed_crates = semver::detect_changed_crates(ctx, &base_ref)?;
            if parsed.scope.is_some() {
                changed_crates.extend(
                    workspace_dependencies::crates_inheriting_changed_dependencies(ctx, &base_ref)?,
                );
            }
            changed_crates.sort();
            changed_crates.dedup();
            if !changed_crates.is_empty() {
                println!(
                    "  Checking crates from changed files: {}",
                    changed_crates.join(", ")
                );
            }
            changed_crates
        }
    };

    // Check for multiple crates changed without a scope
    if crate_path.is_none() && parsed.scope.is_none() {
        let changed_crates = &crates_to_check;

        if changed_crates.len() > 1 {
            let error_msg = format!(
                "Multiple crates changed ({}) but PR title has no scope.\nAdd a scope to indicate which crate this PR primarily affects: `{}(crate-name):`",
                changed_crates.join(", "),
                parsed.commit_type
            );

            ci::error(&ctx.ci, &error_msg);
            ci::write_failure_summary(
                &ctx.ci,
                &*ctx.fs,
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
    }

    if crates_to_check.is_empty() {
        if crate_path.is_none() && parsed.scope.is_none() {
            println!("  Cannot verify breaking flag (no crate detected in changed files)");
            ci::warning(
                &ctx.ci,
                "Cannot verify breaking flag - no crate detected in changed files",
            );
        } else {
            println!("  No crates changed, breaking flag not checked");
        }
        return Ok(());
    }

    let mut released_crates = Vec::new();
    for crate_name in crates_to_check {
        let result = semver::check_crate(ctx, &crate_name, &base_ref)?;
        if result.is_released {
            released_crates.push((crate_name, result));
        }
    }

    if released_crates.is_empty() {
        println!("  Crate not yet released, breaking flag not applicable");
        return Ok(());
    }

    let breaking: Vec<_> = released_crates
        .iter()
        .filter(|(_, result)| result.has_breaking_changes)
        .collect();
    let should_be_breaking = !breaking.is_empty();

    if parsed.breaking && !should_be_breaking {
        // Check for the behavioral-breaking checkbox: cargo-semver-checks only diffs the API
        // surface, so a change that breaks callers without changing a signature never trips it.
        if changeset::has_behavioral_breaking_checkbox(&pr_info.body) {
            println!("  Breaking change check bypassed (behavioral breaking checkbox checked)");
            ci::write_success_summary(
                &ctx.ci,
                &*ctx.fs,
                "Breaking Change Justified as Behavioral",
                "The \"Behavioral breaking change\" checkbox was checked in the PR description.\n\n\
                 This is for a change that breaks callers without changing any function signature or type.",
            );
            return Ok(());
        }

        let has_checkbox = changeset::has_behavioral_breaking_checkbox_present(&pr_info.body);

        let error_msg =
            "Title has `!` (breaking) but cargo-semver-checks found NO breaking API changes.";

        let mut help = "Either:\n- Remove the `!` from the title, or\n".to_string();
        if has_checkbox {
            help.push_str(
                "- Check the \"Behavioral breaking change\" checkbox in the PR description, if this breaks callers without changing the API",
            );
        } else {
            help.push_str(
                "- Add and check this checkbox in your PR description, if this breaks callers without changing the API:\n```\n- [x] Behavioral breaking change (no API-breaking change detected)\n```",
            );
        }

        ci::error(&ctx.ci, error_msg);
        ci::write_failure_summary(
            &ctx.ci,
            &*ctx.fs,
            "Breaking Change Flag Incorrect",
            &format!(
                "The PR title `{}` is marked as breaking (`!`), but `cargo-semver-checks` found **no breaking API changes**.",
                pr_info.title
            ),
            Some(&help),
        );

        bail!("{}\n{}", error_msg, help);
    } else if !parsed.breaking && should_be_breaking {
        // Check for bypass checkbox (for cargo-semver-checks false positives)
        if changeset::has_semver_bypass_checkbox(&pr_info.body) {
            println!("  Breaking change check bypassed (checkbox checked)");
            ci::write_success_summary(
                &ctx.ci,
                &*ctx.fs,
                "Breaking Change Check Bypassed",
                "The \"Not a breaking change\" checkbox was checked in the PR description.\n\n\
                 This bypass should only be used when `cargo-semver-checks` reports a false positive.",
            );
            return Ok(());
        }

        let has_checkbox = changeset::has_semver_bypass_checkbox_present(&pr_info.body);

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

        for (crate_name, result) in &breaking {
            let Some(output) = &result.output else {
                continue;
            };
            details.push_str(&format!(
                "\n\n### Breaking changes detected in `{crate_name}`\n\n```\n"
            ));
            details.push_str(output);
            details.push_str("\n```");

            // Add filtered git diff to the summary
            let diff_report = format_diff_report(ctx, output, &base_ref);
            if !diff_report.is_empty() {
                details.push_str("\n\n### Code changes\n\n");
                details.push_str(&diff_report);
            }

            // Print a nice formatted report to stdout
            print_breaking_changes_report(ctx, output, &base_ref, crate_name);
        }

        // Add bypass option to the help text
        if has_checkbox {
            details.push_str("\n\n**Alternative:** If this is a `cargo-semver-checks` false positive, check the \"Not a breaking change\" checkbox in the PR description.");
        } else {
            details.push_str("\n\n**Alternative:** If this is a `cargo-semver-checks` false positive, add and check this checkbox in your PR description:\n```\n- [x] Not a breaking change (cargo-semver-checks false positive)\n```");
        }

        ci::error(&ctx.ci, &error_msg);
        ci::write_failure_summary(
            &ctx.ci,
            &*ctx.fs,
            "Missing Breaking Change Flag",
            &details,
            None,
        );

        bail!("{}", error_msg);
    } else {
        println!("  Breaking flag matches semver analysis");
    }

    Ok(())
}

/// The title scope, when it names a workspace crate
fn scope_crate(ctx: &Context, parsed: &conventional::ConventionalCommit) -> Result<Option<String>> {
    let Some(scope) = &parsed.scope else {
        return Ok(None);
    };
    let is_crate = ctx
        .metadata
        .crate_paths()?
        .iter()
        .any(|(name, _)| name == scope);
    Ok(is_crate.then(|| scope.clone()))
}

/// Format git diffs for affected files as markdown (for GitHub Step Summary)
fn format_diff_report(ctx: &Context, semver_output: &str, base_ref: &str) -> String {
    let file_locations = extract_file_locations(semver_output);
    if file_locations.is_empty() {
        return String::new();
    }

    let mut report = String::new();
    for (file_path, line_num) in &file_locations {
        if let Ok(diff) = ctx.git.diff_path(base_ref, Path::new(file_path))
            && !diff.is_empty()
        {
            // Filter to the relevant hunk
            let filtered = filter_diff_to_line(&diff, *line_num);
            let diff_to_show = if filtered.is_empty() {
                // Fallback to full diff if no matching hunk
                diff.lines().take(50).collect::<Vec<_>>().join("\n")
            } else {
                filtered
            };

            report.push_str(&format!("**{}:{}**\n\n", file_path, line_num));
            report.push_str("```diff\n");
            report.push_str(&diff_to_show);
            report.push_str("\n```\n\n");
        }
    }
    report
}

/// Extract file locations from cargo-semver-checks output
fn extract_file_locations(output: &str) -> Vec<(String, u32)> {
    let file_regex = Regex::new(r"(?:previously in file|in file)[^\n]*?([^\s]+\.rs):(\d+)")
        .expect("Valid regex");

    let mut seen_files = HashSet::new();
    let mut file_locations = Vec::new();

    for cap in file_regex.captures_iter(output) {
        let file_path = cap.get(1).map(|m| m.as_str()).unwrap_or("");
        let line_num: u32 = cap
            .get(2)
            .and_then(|m| m.as_str().parse().ok())
            .unwrap_or(0);

        let normalized = normalize_file_path(file_path);
        if seen_files.insert(normalized.clone()) {
            file_locations.push((normalized, line_num));
        }
    }

    file_locations
}

/// Print a formatted report of breaking changes with git diffs
fn print_breaking_changes_report(ctx: &Context, output: &str, base_ref: &str, crate_name: &str) {
    println!();
    println!("╭─────────────────────────────────────────────────────────────╮");
    println!("│  Breaking Changes Report: {:<32} │", crate_name);
    println!("╰─────────────────────────────────────────────────────────────╯");
    println!();

    let file_locations = extract_file_locations(output);

    // Print the semver output summary
    println!("cargo-semver-checks found:");
    println!();
    for line in output.lines() {
        if line.starts_with("---") || line.starts_with("Failed in:") || line.contains("::") {
            println!("  {line}");
        }
    }
    println!();

    // Show git diff for affected files
    if !file_locations.is_empty() {
        println!("─────────────────────────────────────────────────────────────");
        println!("Git diff for affected lines:");
        println!();

        for (file_path, line_num) in &file_locations {
            show_file_diff(ctx, base_ref, file_path, *line_num);
        }
    }

    println!("─────────────────────────────────────────────────────────────");
}

/// Normalize a file path to a relative workspace path
fn normalize_file_path(path: &str) -> String {
    // Handle paths from cargo-semver-checks which may look like:
    // /Users/foo/.../target/semver-checks/git-origin_main/.../apollo-opentelemetry/crates/apollo-opentelemetry/src/telemetry.rs
    // We need to extract the workspace-relative path starting from the crate name

    // Look for common workspace crate patterns
    let patterns = [
        "apollo-opentelemetry/",
        "apollo-configuration/",
        "apollo-build-tools/",
    ];

    for pattern in patterns {
        if let Some(idx) = path.find(pattern) {
            return path[idx..].to_string();
        }
    }

    // Fallback: try to extract from /src/ boundary
    if let Some(idx) = path.rfind("/src/") {
        let prefix = &path[..idx];
        if let Some(crate_idx) = prefix.rfind('/') {
            return path[crate_idx + 1..].to_string();
        }
    }

    path.to_string()
}

/// Show a git diff for a specific file, filtered to the relevant hunk
fn show_file_diff(ctx: &Context, base_ref: &str, file_path: &str, target_line: u32) {
    println!("📄 {file_path}:{target_line}");
    println!();

    // Run git diff for this file
    match ctx.git.diff_path(base_ref, Path::new(file_path)) {
        Ok(diff) if !diff.is_empty() => {
            // Filter to only show the hunk containing the target line
            let filtered = filter_diff_to_line(&diff, target_line);
            if filtered.is_empty() {
                // Fallback: show limited diff if no matching hunk found
                for line in diff.lines().take(30) {
                    println!("  {line}");
                }
            } else {
                for line in filtered.lines() {
                    // Colorize the diff output
                    if line.starts_with('+') && !line.starts_with("+++") {
                        println!("  {}", line.green());
                    } else if line.starts_with('-') && !line.starts_with("---") {
                        println!("  {}", line.red());
                    } else if line.starts_with("@@") {
                        println!("  {}", line.cyan());
                    } else {
                        println!("  {line}");
                    }
                }
            }
            println!();
        }
        Ok(_) => {
            println!("  (no changes in {base_ref}..HEAD)");
            println!();
        }
        Err(e) => {
            println!("  (could not get diff: {e})");
            println!();
        }
    }
}

/// Filter a diff to only include the hunk containing a specific line number
fn filter_diff_to_line(diff: &str, target_line: u32) -> String {
    let hunk_regex =
        Regex::new(r"^@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@").expect("Valid regex");

    let mut result = String::new();
    let mut current_hunk = String::new();
    let mut hunk_matches = false;

    for line in diff.lines() {
        if let Some(caps) = hunk_regex.captures(line) {
            // Save previous hunk if it matched
            if hunk_matches && !current_hunk.is_empty() {
                result.push_str(&current_hunk);
                result.push('\n');
            }

            // Parse the old file range (the baseline where the breaking change was)
            let old_start: u32 = caps
                .get(1)
                .and_then(|m| m.as_str().parse().ok())
                .unwrap_or(0);
            let old_count: u32 = caps
                .get(2)
                .and_then(|m| m.as_str().parse().ok())
                .unwrap_or(1);
            let old_end = old_start + old_count;

            // Check if target line falls within this hunk's range (with some padding)
            let padding = 5;
            hunk_matches = target_line >= old_start.saturating_sub(padding)
                && target_line <= old_end + padding;

            current_hunk.clear();
            current_hunk.push_str(line);
            current_hunk.push('\n');
        } else if !current_hunk.is_empty() {
            current_hunk.push_str(line);
            current_hunk.push('\n');
        }
    }

    // Don't forget the last hunk
    if hunk_matches && !current_hunk.is_empty() {
        result.push_str(&current_hunk);
    }

    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::{
        Context, CrateMeta, FakeCargoOps, FakeFileOps, FakeGitOps, FakeGithubOps, FakeMetadataOps,
        FakeSemverOps, SemverCall,
    };
    use crate::support::workspace_dependencies::fixture::*;

    /// A release tag for each crate the tests use, so the fake semver result decides the outcome
    const RELEASE_TAGS: [&str; 5] = [
        "my-crate@0.1.0",
        "foo@0.1.0",
        "bar@0.1.0",
        "inherits-http@0.1.0",
        "other@0.1.0",
    ];

    fn make_pr_info(title: &str) -> PrInfo {
        PrInfo {
            number: 123,
            title: title.to_string(),
            base_ref_name: "main".to_string(),
            body: String::new(),
            ..Default::default()
        }
    }

    fn test_context(git: FakeGitOps, metadata: FakeMetadataOps, semver: FakeSemverOps) -> Context {
        Context::test_with_all_fakes(
            git,
            FakeCargoOps::new(),
            FakeGithubOps::new(),
            FakeFileOps::new(),
            metadata,
            semver,
        )
    }

    #[test]
    fn test_invalid_conventional_commit_format() {
        let ctx = test_context(
            FakeGitOps::new(),
            FakeMetadataOps::new(),
            FakeSemverOps::new(),
        );
        let pr_info = make_pr_info("not a conventional commit");

        let result = validate(&None, &ctx, &pr_info);
        assert!(result.is_err());
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("not a valid conventional commit")
        );
    }

    #[test]
    fn test_release_commit_type_skips_breaking_check() {
        let ctx = test_context(
            FakeGitOps::new(),
            FakeMetadataOps::new(),
            FakeSemverOps::new(),
        );
        let pr_info = make_pr_info("release: v1.0.0");

        // Should pass even without any crate setup
        let result = validate(&None, &ctx, &pr_info);
        assert!(result.is_ok());
    }

    #[test]
    fn test_merge_commit_type_skips_breaking_check() {
        let ctx = test_context(
            FakeGitOps::new(),
            FakeMetadataOps::new(),
            FakeSemverOps::new(),
        );
        let pr_info = make_pr_info("merge: branch into main");

        let result = validate(&None, &ctx, &pr_info);
        assert!(result.is_ok());
    }

    #[test]
    fn test_unreleased_crate_passes_breaking_check() {
        let git = FakeGitOps::new().with_changed_files(["my-crate/src/lib.rs"]);
        let metadata =
            FakeMetadataOps::new().with_crate(CrateMeta::library("my-crate", "my-crate"));
        let semver = FakeSemverOps::new().with_unreleased("my-crate");

        let ctx = test_context(git, metadata, semver);
        let pr_info = make_pr_info("feat!: add breaking change");

        // Should pass because crate is not released yet
        let result = validate(&None, &ctx, &pr_info);
        assert!(result.is_ok());
    }

    #[test]
    fn test_breaking_flag_matches_semver_no_error() {
        let git = FakeGitOps::new()
            .with_tags(RELEASE_TAGS)
            .with_changed_files(["my-crate/src/lib.rs"]);
        let metadata =
            FakeMetadataOps::new().with_crate(CrateMeta::library("my-crate", "my-crate"));
        let semver = FakeSemverOps::new().with_breaking("my-crate");

        let ctx = test_context(git, metadata, semver);
        let pr_info = make_pr_info("feat!: remove deprecated API");

        // Title has breaking flag, semver detects breaking changes - should pass
        let result = validate(&None, &ctx, &pr_info);
        assert!(result.is_ok());
    }

    #[test]
    fn test_breaking_flag_without_breaking_changes_errors() {
        let git = FakeGitOps::new()
            .with_tags(RELEASE_TAGS)
            .with_changed_files(["my-crate/src/lib.rs"]);
        let metadata =
            FakeMetadataOps::new().with_crate(CrateMeta::library("my-crate", "my-crate"));
        let semver = FakeSemverOps::new().with_released("my-crate");

        let ctx = test_context(git, metadata, semver);
        let pr_info = make_pr_info("feat!: add feature");

        // Title has breaking flag but semver says no breaking changes
        let result = validate(&None, &ctx, &pr_info);
        assert!(result.is_err());
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("NO breaking API changes")
        );
    }

    #[test]
    fn test_missing_breaking_flag_with_breaking_changes_errors() {
        let git = FakeGitOps::new()
            .with_tags(RELEASE_TAGS)
            .with_changed_files(["my-crate/src/lib.rs"]);
        let metadata =
            FakeMetadataOps::new().with_crate(CrateMeta::library("my-crate", "my-crate"));
        let semver = FakeSemverOps::new().with_breaking("my-crate");

        let ctx = test_context(git, metadata, semver);
        let pr_info = make_pr_info("feat: add feature");

        // Title has no breaking flag but semver detects breaking changes
        let result = validate(&None, &ctx, &pr_info);
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("missing `!`"));
    }

    #[test]
    fn test_multiple_crates_changed_without_scope_errors() {
        let git = FakeGitOps::new()
            .with_tags(RELEASE_TAGS)
            .with_changed_files(["foo/src/lib.rs", "bar/src/lib.rs"]);
        let metadata = FakeMetadataOps::new()
            .with_crate(CrateMeta::library("foo", "foo"))
            .with_crate(CrateMeta::library("bar", "bar"));
        let semver = FakeSemverOps::new();

        let ctx = test_context(git, metadata, semver);
        let pr_info = make_pr_info("feat: add feature");

        let result = validate(&None, &ctx, &pr_info);
        assert!(result.is_err());
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("Multiple crates changed")
        );
    }

    #[test]
    fn test_multiple_crates_with_scope_uses_scope() {
        let git = FakeGitOps::new()
            .with_tags(RELEASE_TAGS)
            .with_changed_files(["foo/src/lib.rs", "bar/src/lib.rs"]);
        let metadata = FakeMetadataOps::new()
            .with_crate(CrateMeta::library("foo", "foo"))
            .with_crate(CrateMeta::library("bar", "bar"));
        let semver = FakeSemverOps::new()
            .with_released("foo")
            .with_released("bar");

        let ctx = test_context(git, metadata, semver);
        let pr_info = make_pr_info("feat(foo): add feature");

        // Scope specifies "foo", and foo has no breaking changes
        let result = validate(&None, &ctx, &pr_info);
        assert!(result.is_ok());
    }

    /// Context where `foo` and `bar` both changed and were released before
    fn two_changed_crates_context(semver: FakeSemverOps) -> Context {
        let git = FakeGitOps::new()
            .with_tags(RELEASE_TAGS)
            .with_changed_files(["foo/Cargo.toml", "bar/Cargo.toml"]);
        let metadata = FakeMetadataOps::new()
            .with_crate(CrateMeta::library("foo", "foo"))
            .with_crate(CrateMeta::library("bar", "bar"));
        test_context(git, metadata, semver)
    }

    /// Context for a PR that changes only the root manifest and lockfile, bumping the `http`
    /// workspace dependency that `inherits-http` uses and `other` doesn't
    fn workspace_dependency_bump_context(semver: FakeSemverOps) -> Context {
        let git = FakeGitOps::new()
            .with_tags(RELEASE_TAGS)
            .with_changed_files(["Cargo.toml", "Cargo.lock"])
            .with_file_content("origin/main", "Cargo.toml", BASE_ROOT_MANIFEST);
        let fs = FakeFileOps::with_files([
            ("/test/workspace/Cargo.toml", HTTP_BUMPED_ROOT_MANIFEST),
            (
                "/test/workspace/inherits-http/Cargo.toml",
                INHERITS_HTTP_MANIFEST,
            ),
            ("/test/workspace/other/Cargo.toml", "[dependencies]\n"),
        ]);
        let metadata = FakeMetadataOps::new()
            .with_crate(CrateMeta::library("inherits-http", "inherits-http"))
            .with_crate(CrateMeta::library("other", "other"));
        Context::test_with_all_fakes(
            git,
            FakeCargoOps::new(),
            FakeGithubOps::new(),
            fs,
            metadata,
            semver,
        )
    }

    #[test]
    fn test_workspace_dependency_bump_checks_inheriting_crates() {
        let semver = FakeSemverOps::new()
            .with_breaking("inherits-http")
            .with_released("other");
        let recorder = semver.recorder();
        let ctx = workspace_dependency_bump_context(semver);
        let pr_info = make_pr_info("chore(deps)!: update rust crate http to v2");

        let result = validate(&None, &ctx, &pr_info);

        assert!(result.is_ok(), "{result:?}");
        let checked: Vec<_> = recorder.calls().into_iter().map(|c| c.crate_name).collect();
        assert_eq!(checked, ["inherits-http"]);
    }

    #[test]
    fn test_workspace_dependency_bump_breaking_without_breaking_changes_errors() {
        let semver = FakeSemverOps::new().with_released("inherits-http");
        let ctx = workspace_dependency_bump_context(semver);
        let pr_info = make_pr_info("chore(deps)!: update rust crate http to v2");

        let result = validate(&None, &ctx, &pr_info);

        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("NO breaking API changes")
        );
    }

    #[test]
    fn test_non_crate_scope_without_changed_crates_passes() {
        let git = FakeGitOps::new()
            .with_tags(RELEASE_TAGS)
            .with_changed_files([".github/workflows/ci.yml"]);
        let metadata = FakeMetadataOps::new().with_crate(CrateMeta::library("foo", "foo"));
        let semver = FakeSemverOps::new();
        let recorder = semver.recorder();
        let ctx = test_context(git, metadata, semver);
        let pr_info = make_pr_info("ci(deps): update actions/checkout to v5");

        let result = validate(&None, &ctx, &pr_info);

        assert!(result.is_ok(), "{result:?}");
        assert!(recorder.calls().is_empty());
    }

    #[test]
    fn test_non_crate_scope_checks_every_changed_crate() {
        let semver = FakeSemverOps::new()
            .with_released("foo")
            .with_breaking("bar");
        let recorder = semver.recorder();
        let ctx = two_changed_crates_context(semver);
        let pr_info = make_pr_info("chore(deps)!: update rust crate http to v2");

        let result = validate(&None, &ctx, &pr_info);

        assert!(result.is_ok(), "{result:?}");
        let mut checked: Vec<_> = recorder.calls().into_iter().map(|c| c.crate_name).collect();
        checked.sort();
        assert_eq!(checked, ["bar", "foo"]);
    }

    #[test]
    fn test_non_crate_scope_breaking_without_breaking_changes_errors() {
        let semver = FakeSemverOps::new()
            .with_released("foo")
            .with_released("bar");
        let ctx = two_changed_crates_context(semver);
        let pr_info = make_pr_info("chore(deps)!: update rust crate http to v2");

        let result = validate(&None, &ctx, &pr_info);

        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("NO breaking API changes")
        );
    }

    #[test]
    fn test_non_crate_scope_missing_breaking_flag_errors() {
        let semver = FakeSemverOps::new()
            .with_released("foo")
            .with_breaking("bar");
        let ctx = two_changed_crates_context(semver);
        let pr_info = make_pr_info("fix(deps): update rust crate http to v2");

        let result = validate(&None, &ctx, &pr_info);

        assert!(result.unwrap_err().to_string().contains("missing `!`"));
    }

    #[test]
    fn test_merge_back_pr_skips_semver_checks() {
        let semver = FakeSemverOps::new()
            .with_breaking("foo")
            .with_breaking("bar");
        let recorder = semver.recorder();
        let ctx = two_changed_crates_context(semver);
        let pr_info = make_pr_info("chore(reconcile): foo v0.2.0 release");

        let result = validate(&None, &ctx, &pr_info);

        assert!(result.is_ok(), "{result:?}");
        assert!(recorder.calls().is_empty());
    }

    #[test]
    fn test_non_crate_scope_without_breaking_changes_passes() {
        let semver = FakeSemverOps::new()
            .with_released("foo")
            .with_released("bar");
        let ctx = two_changed_crates_context(semver);
        let pr_info = make_pr_info("chore(deps): update rust crate serde to v1.0.200");

        let result = validate(&None, &ctx, &pr_info);

        assert!(result.is_ok(), "{result:?}");
    }

    #[test]
    fn test_crate_path_overrides_scope() {
        let git = FakeGitOps::new()
            .with_tags(RELEASE_TAGS)
            .with_changed_files(["foo/src/lib.rs"]);
        let metadata = FakeMetadataOps::new()
            .with_crate(CrateMeta::library("foo", "foo"))
            .with_crate(CrateMeta::library("bar", "bar"));
        let semver = FakeSemverOps::new()
            .with_released("foo")
            .with_breaking("bar");

        let ctx = test_context(git, metadata, semver);
        let pr_info = make_pr_info("feat(bar): add feature");

        // Scope says "bar" which has breaking changes, but crate_path says "foo"
        let crate_path = Some("foo".to_string());
        let result = validate(&crate_path, &ctx, &pr_info);

        // Should use foo (no breaking changes) not bar
        assert!(result.is_ok());
    }

    #[test]
    fn test_no_changed_crates_warns_but_passes() {
        let git = FakeGitOps::new()
            .with_tags(RELEASE_TAGS)
            .with_changed_files(["README.md"]);
        let metadata = FakeMetadataOps::new().with_crate(CrateMeta::library("foo", "foo"));
        let semver = FakeSemverOps::new();

        let ctx = test_context(git, metadata, semver);
        let pr_info = make_pr_info("docs: update readme");

        // No crate detected, should warn but pass
        let result = validate(&None, &ctx, &pr_info);
        assert!(result.is_ok());
    }

    #[test]
    fn test_auto_detection_with_single_changed_crate() {
        let git = FakeGitOps::new()
            .with_tags(RELEASE_TAGS)
            .with_changed_files(["my-crate/src/lib.rs"]);
        let metadata =
            FakeMetadataOps::new().with_crate(CrateMeta::library("my-crate", "my-crate"));
        let semver = FakeSemverOps::new().with_released("my-crate");

        let ctx = test_context(git, metadata, semver);
        let pr_info = make_pr_info("fix: resolve bug");

        // Should auto-detect my-crate and validate against it
        let result = validate(&None, &ctx, &pr_info);
        assert!(result.is_ok());
    }

    #[test]
    fn test_non_breaking_commit_with_released_crate_passes() {
        let git = FakeGitOps::new()
            .with_tags(RELEASE_TAGS)
            .with_changed_files(["my-crate/src/lib.rs"]);
        let metadata =
            FakeMetadataOps::new().with_crate(CrateMeta::library("my-crate", "my-crate"));
        let semver = FakeSemverOps::new().with_released("my-crate");

        let ctx = test_context(git, metadata, semver);
        let pr_info = make_pr_info("feat: add new feature");

        // No breaking flag, no breaking changes - should pass
        let result = validate(&None, &ctx, &pr_info);
        assert!(result.is_ok());
    }

    #[test]
    fn test_semver_check_uses_pr_base_ref() {
        let git = FakeGitOps::new()
            .with_tags(RELEASE_TAGS)
            .with_changed_files(["my-crate/src/lib.rs"]);
        let metadata =
            FakeMetadataOps::new().with_crate(CrateMeta::library("my-crate", "my-crate"));
        let semver = FakeSemverOps::new().with_released("my-crate");
        let recorder = semver.recorder();

        let ctx = test_context(git, metadata, semver);
        let pr_info = PrInfo {
            number: 123,
            title: "feat: add feature".to_string(),
            base_ref_name: "develop".to_string(), // Non-default base branch
            body: String::new(),
            ..Default::default()
        };

        let _ = validate(&None, &ctx, &pr_info);

        // Verify semver check was called with the correct base_ref
        let calls = recorder.calls();
        assert_eq!(calls.len(), 1);
        assert_eq!(
            calls[0],
            SemverCall {
                crate_name: "my-crate".to_string(),
                base_ref: "origin/develop".to_string(), // Should use PR's base branch
            }
        );
    }

    #[test]
    fn test_semver_bypass_checkbox_skips_breaking_check() {
        let git = FakeGitOps::new()
            .with_tags(RELEASE_TAGS)
            .with_changed_files(["my-crate/src/lib.rs"]);
        let metadata =
            FakeMetadataOps::new().with_crate(CrateMeta::library("my-crate", "my-crate"));
        let semver = FakeSemverOps::new().with_breaking("my-crate");

        let ctx = test_context(git, metadata, semver);
        let pr_info = PrInfo {
            number: 123,
            title: "feat: add feature".to_string(),
            base_ref_name: "main".to_string(),
            body: "## Change\n\n- [x] Not a breaking change\n\nSome change".to_string(),
            ..Default::default()
        };

        // Title has no breaking flag but semver detects breaking changes
        // However, the bypass checkbox is checked, so it should pass
        let result = validate(&None, &ctx, &pr_info);
        assert!(result.is_ok(), "Semver bypass checkbox should skip check");
    }

    #[test]
    fn test_semver_bypass_checkbox_unchecked_still_fails() {
        let git = FakeGitOps::new()
            .with_tags(RELEASE_TAGS)
            .with_changed_files(["my-crate/src/lib.rs"]);
        let metadata =
            FakeMetadataOps::new().with_crate(CrateMeta::library("my-crate", "my-crate"));
        let semver = FakeSemverOps::new().with_breaking("my-crate");

        let ctx = test_context(git, metadata, semver);
        let pr_info = PrInfo {
            number: 123,
            title: "feat: add feature".to_string(),
            base_ref_name: "main".to_string(),
            body: "## Change\n\n- [ ] Not a breaking change\n\nSome change".to_string(),
            ..Default::default()
        };

        // Title has no breaking flag, semver detects breaking changes,
        // and checkbox is present but unchecked - should still fail
        let result = validate(&None, &ctx, &pr_info);
        assert!(result.is_err(), "Unchecked bypass checkbox should not skip");
        let err = result.unwrap_err().to_string();
        assert!(err.contains("missing `!`"));
    }

    #[test]
    fn test_behavioral_breaking_checkbox_skips_breaking_check() {
        let git = FakeGitOps::new()
            .with_tags(RELEASE_TAGS)
            .with_changed_files(["my-crate/src/lib.rs"]);
        let metadata =
            FakeMetadataOps::new().with_crate(CrateMeta::library("my-crate", "my-crate"));
        let semver = FakeSemverOps::new().with_released("my-crate");

        let ctx = test_context(git, metadata, semver);
        let pr_info = PrInfo {
            number: 123,
            title: "feat!: add feature".to_string(),
            base_ref_name: "main".to_string(),
            body: "## Change\n\n- [x] Behavioral breaking change\n\nSome change".to_string(),
            ..Default::default()
        };

        // Title has `!` but semver finds no API-breaking changes; the behavioral checkbox
        // justifies it, so it should pass
        let result = validate(&None, &ctx, &pr_info);
        assert!(
            result.is_ok(),
            "Behavioral breaking checkbox should skip check"
        );
    }

    #[test]
    fn test_behavioral_breaking_checkbox_unchecked_still_fails() {
        let git = FakeGitOps::new()
            .with_tags(RELEASE_TAGS)
            .with_changed_files(["my-crate/src/lib.rs"]);
        let metadata =
            FakeMetadataOps::new().with_crate(CrateMeta::library("my-crate", "my-crate"));
        let semver = FakeSemverOps::new().with_released("my-crate");

        let ctx = test_context(git, metadata, semver);
        let pr_info = PrInfo {
            number: 123,
            title: "feat!: add feature".to_string(),
            base_ref_name: "main".to_string(),
            body: "## Change\n\n- [ ] Behavioral breaking change\n\nSome change".to_string(),
            ..Default::default()
        };

        // Title has `!`, semver finds no API-breaking changes, and the checkbox is present
        // but unchecked - should still fail
        let result = validate(&None, &ctx, &pr_info);
        assert!(
            result.is_err(),
            "Unchecked behavioral breaking checkbox should not skip"
        );
        let err = result.unwrap_err().to_string();
        assert!(err.contains("NO breaking API changes"));
    }

    #[test]
    fn test_normalize_file_path_with_semver_cache_path() {
        // cargo-semver-checks stores baseline in target/semver-checks/...
        let path = "/Users/foo/git/apollo-platform-rs/target/semver-checks/git-origin_main/abc123/apollo-opentelemetry/crates/apollo-opentelemetry/src/telemetry.rs";
        let result = super::normalize_file_path(path);
        assert_eq!(
            result,
            "apollo-opentelemetry/crates/apollo-opentelemetry/src/telemetry.rs"
        );
    }

    #[test]
    fn test_normalize_file_path_already_relative() {
        let path = "apollo-opentelemetry/src/lib.rs";
        let result = super::normalize_file_path(path);
        assert_eq!(result, "apollo-opentelemetry/src/lib.rs");
    }

    #[test]
    fn test_normalize_file_path_with_configuration_crate() {
        let path = "/some/path/target/semver-checks/apollo-configuration/src/lib.rs";
        let result = super::normalize_file_path(path);
        assert_eq!(result, "apollo-configuration/src/lib.rs");
    }

    #[test]
    fn test_normalize_file_path_with_build_tools_crate() {
        let path = "/foo/bar/apollo-build-tools/src/main.rs";
        let result = super::normalize_file_path(path);
        assert_eq!(result, "apollo-build-tools/src/main.rs");
    }

    #[test]
    fn test_normalize_file_path_fallback_to_src_boundary() {
        // Unknown crate falls back to extracting from /src/ boundary
        let path = "/some/path/unknown-crate/src/lib.rs";
        let result = super::normalize_file_path(path);
        assert_eq!(result, "unknown-crate/src/lib.rs");
    }

    #[test]
    fn test_normalize_file_path_no_match() {
        // If nothing matches, return as-is
        let path = "just-a-file.rs";
        let result = super::normalize_file_path(path);
        assert_eq!(result, "just-a-file.rs");
    }

    #[test]
    fn test_extract_file_locations_from_semver_output() {
        let output = "--- failure inherent_method_missing: pub method removed ---\n\
            Failed in:\n\
            Telemetry::tracer_provider, previously in file /path/apollo-opentelemetry/crates/apollo-opentelemetry/src/telemetry.rs:587";

        let locations = super::extract_file_locations(output);
        assert_eq!(locations.len(), 1);
        assert_eq!(
            locations[0].0,
            "apollo-opentelemetry/crates/apollo-opentelemetry/src/telemetry.rs"
        );
        assert_eq!(locations[0].1, 587);
    }

    #[test]
    fn test_extract_file_locations_deduplicates_same_file() {
        let output = "Failed in:\n\
            Foo::bar, previously in file /path/apollo-opentelemetry/src/foo.rs:10\n\
            Foo::baz, previously in file /path/apollo-opentelemetry/src/foo.rs:20";

        let locations = super::extract_file_locations(output);
        assert_eq!(locations.len(), 1); // Same file, keeps first line number
        assert_eq!(locations[0].1, 10);
    }

    #[test]
    fn test_filter_diff_to_line_extracts_relevant_hunk() {
        let diff = "\
diff --git a/src/lib.rs b/src/lib.rs
--- a/src/lib.rs
+++ b/src/lib.rs
@@ -10,5 +10,5 @@ fn early_function() {
 }
-fn removed_early() {}
+fn added_early() {}
 fn other() {}
@@ -580,7 +580,7 @@ impl Telemetry {
     /// Doc comment
-    pub fn tracer_provider(&self) -> Option<&Provider> {
+    pub fn tracer_providere(&self) -> Option<&Provider> {
         self.provider.as_ref()
     }
@@ -700,3 +700,3 @@ fn late_function() {
-fn removed_late() {}
+fn added_late() {}
";

        // Should only get the hunk around line 587
        let result = super::filter_diff_to_line(diff, 587);
        assert!(result.contains("tracer_provider"));
        assert!(!result.contains("removed_early")); // Line 10 hunk excluded
        assert!(!result.contains("removed_late")); // Line 700 hunk excluded
    }

    #[test]
    fn test_filter_diff_to_line_returns_empty_when_no_match() {
        let diff = "@@ -10,5 +10,5 @@\n-old\n+new\n";
        let result = super::filter_diff_to_line(diff, 500);
        assert!(result.is_empty());
    }

    #[test]
    fn test_format_diff_report_includes_filtered_diff() {
        let git = FakeGitOps::new().with_diff(
            "origin/main",
            "@@ -580,7 +580,7 @@\n-pub fn foo()\n+pub fn fooo()\n",
        );
        let ctx = test_context(git, FakeMetadataOps::new(), FakeSemverOps::new());

        let output = "Failed in:\n\
            Foo::foo, previously in file /path/apollo-opentelemetry/src/lib.rs:585";

        let report = super::format_diff_report(&ctx, output, "origin/main");
        assert!(report.contains("```diff"));
        assert!(report.contains(":585**")); // Shows line number
    }
}
