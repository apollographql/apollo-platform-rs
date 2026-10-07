//! PR body validation

use crate::services::{Context, PrInfo};
use crate::support::ci;
use miette::{Result, bail};

/// Required sections in PR body
const REQUIRED_SECTIONS: &[(&str, &str)] = &[
    ("## Change", "Describe what this PR changes and why"),
    ("## Impact", "Who is affected? What are the risks?"),
    (
        "## Review Strategy",
        "How should reviewers approach this PR?",
    ),
];

/// Help text for PR body format
pub(super) const PR_BODY_HELP: &str = r#"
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

/// Validate PR body contains required sections
pub(super) fn validate(ctx: &Context, pr_info: &PrInfo) -> Result<()> {
    println!("Validating body...");

    // Skip validation for release PRs
    if pr_info.title.starts_with("release:") {
        println!("  Skipping body validation for release PR");
        ci::write_success_summary(
            &ctx.ci,
            &*ctx.fs,
            "PR Body Validation Skipped",
            "Release PRs use a different format and are exempt from body validation.",
        );
        return Ok(());
    }

    // Skip validation for reconciliation PRs
    if is_reconciliation_pr(&pr_info.title) {
        println!("  Skipping body validation for reconciliation PR");
        ci::write_success_summary(
            &ctx.ci,
            &*ctx.fs,
            "PR Body Validation Skipped",
            "Reconciliation PRs are auto-generated and exempt from body validation.",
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
            &ctx.ci,
            &*ctx.fs,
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

        ci::error(&ctx.ci, &error_msg);
        ci::write_failure_summary(
            &ctx.ci,
            &*ctx.fs,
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

/// Check if this is a reconciliation PR (merging release back to main)
pub(super) fn is_reconciliation_pr(title: &str) -> bool {
    title.contains("chore(reconcile)")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::fake::{
        FakeCargoOps, FakeFileOps, FakeGitOps, FakeGithubOps, FakeMetadataOps, FakeSemverOps,
    };

    fn test_context() -> Context {
        Context::test_with_all_fakes(
            FakeGitOps::new(),
            FakeCargoOps::new(),
            FakeGithubOps::new(),
            FakeFileOps::new(),
            FakeMetadataOps::new(),
            FakeSemverOps::new(),
        )
    }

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

    /// Check if the body contains all required sections
    fn has_all_required_sections(body: &str) -> bool {
        REQUIRED_SECTIONS
            .iter()
            .all(|(section, _)| body.contains(section))
    }

    /// Get list of missing sections from a PR body
    fn get_missing_sections(body: &str) -> Vec<&'static str> {
        REQUIRED_SECTIONS
            .iter()
            .filter(|(section, _)| !body.contains(section))
            .map(|(section, _)| *section)
            .collect()
    }

    #[test]
    fn test_has_all_required_sections_complete() {
        let body =
            "## Change\nSome change\n\n## Impact\nSome impact\n\n## Review Strategy\nReview this";
        assert!(has_all_required_sections(body));
    }

    #[test]
    fn test_has_all_required_sections_missing_one() {
        let body = "## Change\nSome change\n\n## Impact\nSome impact";
        assert!(!has_all_required_sections(body));
    }

    #[test]
    fn test_has_all_required_sections_empty() {
        let body = "";
        assert!(!has_all_required_sections(body));
    }

    #[test]
    fn test_get_missing_sections_none_missing() {
        let body =
            "## Change\nSome change\n\n## Impact\nSome impact\n\n## Review Strategy\nReview this";
        assert!(get_missing_sections(body).is_empty());
    }

    #[test]
    fn test_get_missing_sections_one_missing() {
        let body = "## Change\nSome change\n\n## Impact\nSome impact";
        let missing = get_missing_sections(body);
        assert_eq!(missing, vec!["## Review Strategy"]);
    }

    #[test]
    fn test_get_missing_sections_all_missing() {
        let body = "Just some text";
        let missing = get_missing_sections(body);
        assert_eq!(missing.len(), 3);
        assert!(missing.contains(&"## Change"));
        assert!(missing.contains(&"## Impact"));
        assert!(missing.contains(&"## Review Strategy"));
    }

    #[test]
    fn test_is_reconciliation_pr_true() {
        assert!(is_reconciliation_pr(
            "chore(reconcile): merge release back to main"
        ));
    }

    #[test]
    fn test_is_reconciliation_pr_false() {
        assert!(!is_reconciliation_pr("feat: add new feature"));
        assert!(!is_reconciliation_pr("chore: update something"));
    }

    #[test]
    fn test_validate_with_all_sections() {
        let ctx = test_context();
        let body = "## Change\nSome change\n\n## Impact\nSome impact\n\n## Review Strategy\nReview";
        let pr = make_pr("feat: add feature", body);

        let result = validate(&ctx, &pr);
        assert!(result.is_ok());
    }

    #[test]
    fn test_validate_missing_section() {
        let ctx = test_context();
        let body = "## Change\nSome change\n\n## Impact\nSome impact";
        let pr = make_pr("feat: add feature", body);

        let result = validate(&ctx, &pr);
        assert!(result.is_err());
        let err = result.unwrap_err().to_string();
        assert!(err.contains("## Review Strategy"));
    }

    #[test]
    fn test_validate_missing_all_sections() {
        let ctx = test_context();
        let pr = make_pr("feat: add feature", "Just some text without sections");

        let result = validate(&ctx, &pr);
        assert!(result.is_err());
        let err = result.unwrap_err().to_string();
        assert!(err.contains("## Change"));
        assert!(err.contains("## Impact"));
        assert!(err.contains("## Review Strategy"));
    }

    #[test]
    fn test_validate_skips_release_pr() {
        let ctx = test_context();
        // Release PR has no body sections but should pass
        let pr = make_pr("release: apollo-errors v1.0.0", "");

        let result = validate(&ctx, &pr);
        assert!(result.is_ok());
    }

    #[test]
    fn test_validate_skips_reconciliation_pr() {
        let ctx = test_context();
        // Reconciliation PR has no body sections but should pass
        let pr = make_pr("chore(reconcile): apollo-errors v1.0.0 release", "");

        let result = validate(&ctx, &pr);
        assert!(result.is_ok());
    }

    #[test]
    fn test_validate_empty_body() {
        let ctx = test_context();
        let pr = make_pr("feat: add feature", "");

        let result = validate(&ctx, &pr);
        assert!(result.is_err());
    }
}
