//! PR title validation

use super::changeset;
use crate::services::{Context, PrInfo};
use crate::support::{ci, conventional, semver};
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

    let base_ref = pr_info.base_ref();

    // Determine which crate to check
    let crate_to_check = crate_path
        .as_ref()
        .and_then(|p| {
            Path::new(p)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
        })
        .or_else(|| parsed.scope.clone())
        .or_else(|| {
            let crates = semver::detect_changed_crates(ctx, &base_ref).unwrap_or_default();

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
        let changed_crates = semver::detect_changed_crates(ctx, &base_ref).unwrap_or_default();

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

        println!("  Cannot verify breaking flag (no crate detected in changed files)");
        ci::warning(
            &ctx.ci,
            "Cannot verify breaking flag - no crate detected in changed files",
        );
        return Ok(());
    }

    let crate_name = crate_to_check.expect("Checked above");

    let semver_result = semver::check_crate(ctx, &crate_name, &base_ref)?;

    if !semver_result.is_released {
        println!("  Crate not yet released, breaking flag not applicable");
        return Ok(());
    }

    let should_be_breaking = semver_result.has_breaking_changes;

    if parsed.breaking && !should_be_breaking {
        let error_msg =
            "Title has `!` (breaking) but cargo-semver-checks found NO breaking API changes.";
        let help = "Either:\n- Remove the `!` from the title, or\n- Explain why this is a breaking change (behavioral, not API)";

        ci::error(&ctx.ci, error_msg);
        ci::write_failure_summary(
            &ctx.ci,
            &*ctx.fs,
            "Breaking Change Flag Incorrect",
            &format!(
                "The PR title `{}` is marked as breaking (`!`), but `cargo-semver-checks` found **no breaking API changes**.",
                pr_info.title
            ),
            Some(help),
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

        if let Some(ref output) = semver_result.output {
            details.push_str("\n\n### Breaking changes detected\n\n```\n");
            details.push_str(output);
            details.push_str("\n```");

            // Print a nice formatted report to stdout
            print_breaking_changes_report(ctx, output, &base_ref, &crate_name);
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

/// Print a formatted report of breaking changes with git diffs
fn print_breaking_changes_report(ctx: &Context, output: &str, base_ref: &str, crate_name: &str) {
    println!();
    println!("╭─────────────────────────────────────────────────────────────╮");
    println!("│  Breaking Changes Report: {:<32} │", crate_name);
    println!("╰─────────────────────────────────────────────────────────────╯");
    println!();

    // Extract file paths from the semver output
    // Pattern: "previously in file .../path/to/file.rs:123"
    let file_regex = Regex::new(r"(?:previously in file|in file)[^\n]*?([^\s]+\.rs):(\d+)")
        .expect("Valid regex");

    let mut seen_files = HashSet::new();
    let mut file_locations: Vec<(String, u32)> = Vec::new();

    for cap in file_regex.captures_iter(output) {
        let file_path = cap.get(1).map(|m| m.as_str()).unwrap_or("");
        let line_num: u32 = cap
            .get(2)
            .and_then(|m| m.as_str().parse().ok())
            .unwrap_or(0);

        // Normalize the path - extract just the relative part from workspace
        let normalized = normalize_file_path(file_path);
        if seen_files.insert(normalized.clone()) {
            file_locations.push((normalized, line_num));
        }
    }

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
        println!("Git diff for affected files:");
        println!();

        for (file_path, _line_num) in &file_locations {
            show_file_diff(ctx, base_ref, file_path);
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

/// Show a git diff for a specific file
fn show_file_diff(ctx: &Context, base_ref: &str, file_path: &str) {
    println!("📄 {file_path}");
    println!();

    // Run git diff for this file
    match ctx.git.diff_path(base_ref, Path::new(file_path)) {
        Ok(diff) if !diff.is_empty() => {
            // Show a condensed diff - limit lines and format nicely
            let lines: Vec<&str> = diff.lines().collect();
            let max_lines = 50;

            for (idx, line) in lines.iter().enumerate() {
                if idx >= max_lines {
                    let remaining = lines.len() - idx;
                    if remaining > 0 {
                        println!("  ... ({remaining} more lines)");
                    }
                    break;
                }

                // Colorize the diff output
                let formatted = if line.starts_with('+') && !line.starts_with("+++") {
                    format!("\x1b[32m  {line}\x1b[0m") // Green for additions
                } else if line.starts_with('-') && !line.starts_with("---") {
                    format!("\x1b[31m  {line}\x1b[0m") // Red for deletions
                } else if line.starts_with("@@") {
                    format!("\x1b[36m  {line}\x1b[0m") // Cyan for hunk headers
                } else {
                    format!("  {line}")
                };
                println!("{formatted}");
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::{
        Context, CrateMeta, FakeCargoOps, FakeFileOps, FakeGitOps, FakeGithubOps, FakeMetadataOps,
        FakeSemverOps, SemverCall,
    };

    fn make_pr_info(title: &str) -> PrInfo {
        PrInfo {
            number: 123,
            title: title.to_string(),
            base_ref_name: "main".to_string(),
            body: String::new(),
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
        let git = FakeGitOps::new().with_changed_files(["my-crate/src/lib.rs"]);
        let metadata =
            FakeMetadataOps::new().with_crate(CrateMeta::library("my-crate", "my-crate"));
        let semver = FakeSemverOps::new().with_breaking("my-crate", "my-crate@1.0.0");

        let ctx = test_context(git, metadata, semver);
        let pr_info = make_pr_info("feat!: remove deprecated API");

        // Title has breaking flag, semver detects breaking changes - should pass
        let result = validate(&None, &ctx, &pr_info);
        assert!(result.is_ok());
    }

    #[test]
    fn test_breaking_flag_without_breaking_changes_errors() {
        let git = FakeGitOps::new().with_changed_files(["my-crate/src/lib.rs"]);
        let metadata =
            FakeMetadataOps::new().with_crate(CrateMeta::library("my-crate", "my-crate"));
        let semver = FakeSemverOps::new().with_released("my-crate", "my-crate@1.0.0");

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
        let git = FakeGitOps::new().with_changed_files(["my-crate/src/lib.rs"]);
        let metadata =
            FakeMetadataOps::new().with_crate(CrateMeta::library("my-crate", "my-crate"));
        let semver = FakeSemverOps::new().with_breaking("my-crate", "my-crate@1.0.0");

        let ctx = test_context(git, metadata, semver);
        let pr_info = make_pr_info("feat: add feature");

        // Title has no breaking flag but semver detects breaking changes
        let result = validate(&None, &ctx, &pr_info);
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("missing `!`"));
    }

    #[test]
    fn test_multiple_crates_changed_without_scope_errors() {
        let git = FakeGitOps::new().with_changed_files(["foo/src/lib.rs", "bar/src/lib.rs"]);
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
        let git = FakeGitOps::new().with_changed_files(["foo/src/lib.rs", "bar/src/lib.rs"]);
        let metadata = FakeMetadataOps::new()
            .with_crate(CrateMeta::library("foo", "foo"))
            .with_crate(CrateMeta::library("bar", "bar"));
        let semver = FakeSemverOps::new()
            .with_released("foo", "foo@1.0.0")
            .with_released("bar", "bar@1.0.0");

        let ctx = test_context(git, metadata, semver);
        let pr_info = make_pr_info("feat(foo): add feature");

        // Scope specifies "foo", and foo has no breaking changes
        let result = validate(&None, &ctx, &pr_info);
        assert!(result.is_ok());
    }

    #[test]
    fn test_crate_path_overrides_scope() {
        let git = FakeGitOps::new().with_changed_files(["foo/src/lib.rs"]);
        let metadata = FakeMetadataOps::new()
            .with_crate(CrateMeta::library("foo", "foo"))
            .with_crate(CrateMeta::library("bar", "bar"));
        let semver = FakeSemverOps::new()
            .with_released("foo", "foo@1.0.0")
            .with_breaking("bar", "bar@1.0.0");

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
        let git = FakeGitOps::new().with_changed_files(["README.md"]);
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
        let git = FakeGitOps::new().with_changed_files(["my-crate/src/lib.rs"]);
        let metadata =
            FakeMetadataOps::new().with_crate(CrateMeta::library("my-crate", "my-crate"));
        let semver = FakeSemverOps::new().with_released("my-crate", "my-crate@1.0.0");

        let ctx = test_context(git, metadata, semver);
        let pr_info = make_pr_info("fix: resolve bug");

        // Should auto-detect my-crate and validate against it
        let result = validate(&None, &ctx, &pr_info);
        assert!(result.is_ok());
    }

    #[test]
    fn test_non_breaking_commit_with_released_crate_passes() {
        let git = FakeGitOps::new().with_changed_files(["my-crate/src/lib.rs"]);
        let metadata =
            FakeMetadataOps::new().with_crate(CrateMeta::library("my-crate", "my-crate"));
        let semver = FakeSemverOps::new().with_released("my-crate", "my-crate@1.0.0");

        let ctx = test_context(git, metadata, semver);
        let pr_info = make_pr_info("feat: add new feature");

        // No breaking flag, no breaking changes - should pass
        let result = validate(&None, &ctx, &pr_info);
        assert!(result.is_ok());
    }

    #[test]
    fn test_semver_check_uses_pr_base_ref() {
        let git = FakeGitOps::new().with_changed_files(["my-crate/src/lib.rs"]);
        let metadata =
            FakeMetadataOps::new().with_crate(CrateMeta::library("my-crate", "my-crate"));
        let semver = FakeSemverOps::new().with_released("my-crate", "my-crate@1.0.0");
        let recorder = semver.recorder();

        let ctx = test_context(git, metadata, semver);
        let pr_info = PrInfo {
            number: 123,
            title: "feat: add feature".to_string(),
            base_ref_name: "develop".to_string(), // Non-default base branch
            body: String::new(),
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
        let git = FakeGitOps::new().with_changed_files(["my-crate/src/lib.rs"]);
        let metadata =
            FakeMetadataOps::new().with_crate(CrateMeta::library("my-crate", "my-crate"));
        let semver = FakeSemverOps::new().with_breaking("my-crate", "my-crate@1.0.0");

        let ctx = test_context(git, metadata, semver);
        let pr_info = PrInfo {
            number: 123,
            title: "feat: add feature".to_string(),
            base_ref_name: "main".to_string(),
            body: "## Change\n\n- [x] Not a breaking change\n\nSome change".to_string(),
        };

        // Title has no breaking flag but semver detects breaking changes
        // However, the bypass checkbox is checked, so it should pass
        let result = validate(&None, &ctx, &pr_info);
        assert!(result.is_ok(), "Semver bypass checkbox should skip check");
    }

    #[test]
    fn test_semver_bypass_checkbox_unchecked_still_fails() {
        let git = FakeGitOps::new().with_changed_files(["my-crate/src/lib.rs"]);
        let metadata =
            FakeMetadataOps::new().with_crate(CrateMeta::library("my-crate", "my-crate"));
        let semver = FakeSemverOps::new().with_breaking("my-crate", "my-crate@1.0.0");

        let ctx = test_context(git, metadata, semver);
        let pr_info = PrInfo {
            number: 123,
            title: "feat: add feature".to_string(),
            base_ref_name: "main".to_string(),
            body: "## Change\n\n- [ ] Not a breaking change\n\nSome change".to_string(),
        };

        // Title has no breaking flag, semver detects breaking changes,
        // and checkbox is present but unchecked - should still fail
        let result = validate(&None, &ctx, &pr_info);
        assert!(result.is_err(), "Unchecked bypass checkbox should not skip");
        let err = result.unwrap_err().to_string();
        assert!(err.contains("missing `!`"));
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
}
