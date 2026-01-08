//! PR body validation

use crate::core::{ci, github};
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

/// Validate PR body contains required sections
pub fn validate(pr_info: &github::PrInfo) -> Result<()> {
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

    // Skip validation for reconciliation PRs
    if is_reconciliation_pr(&pr_info.title) {
        println!("  Skipping body validation for reconciliation PR");
        ci::write_success_summary(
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

/// Check if this is a reconciliation PR (merging release back to main)
pub fn is_reconciliation_pr(title: &str) -> bool {
    title.contains("chore(reconcile)")
}
