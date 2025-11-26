//! Validate PR body

use crate::core::ci;
use clap::Args;
use miette::{bail, IntoDiagnostic, Result};
use std::path::Path;
use std::process::Command;

/// Required sections in PR body
const REQUIRED_SECTIONS: &[(&str, &str)] = &[
    ("## Change", "Describe what this PR changes and why"),
    ("## Impact", "Who is affected? What are the risks?"),
    (
        "## Review Strategy",
        "How should reviewers approach this PR?",
    ),
];

/// Check if a PR title indicates a release PR (exempt from body validation)
fn is_release_pr(title: &str) -> bool {
    title.starts_with("chore(release):")
}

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
pub struct BodyCmd {
    /// PR number to validate (uses current branch's PR if not specified)
    #[arg(value_name = "PR_NUMBER")]
    pub pr_number: Option<u32>,
}

impl BodyCmd {
    pub fn run(&self, workspace_root: &Path) -> Result<()> {
        let (pr_number, title, body) = self.get_pr_info(workspace_root)?;

        println!("Validating PR #{} body...", pr_number);

        // Skip validation for release PRs (created by release automation)
        if is_release_pr(&title) {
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
            if body.contains(section) {
                found_sections.push((*section, *description));
                println!("  ✓ Found {}", section);
            } else {
                missing_sections.push((*section, *description));
                println!("  ✗ Missing {}", section);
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

            println!("\n✅ PR body validation passed");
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

    fn get_pr_info(&self, workspace_root: &Path) -> Result<(u32, String, String)> {
        let pr_arg = match self.pr_number {
            Some(n) => n.to_string(),
            None => String::new(),
        };

        let mut args = vec!["pr", "view", "--json", "number,title,body"];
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
            json["body"].as_str().unwrap_or("").to_string(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_is_release_pr() {
        // Release PR titles should be detected
        assert!(is_release_pr("chore(release): apollo-errors v0.0.0"));
        assert!(is_release_pr("chore(release): apollo-cache v1.2.3"));

        // Non-release PR titles should not be detected
        assert!(!is_release_pr("feat: add new feature"));
        assert!(!is_release_pr("fix: resolve bug"));
        assert!(!is_release_pr("chore: update dependencies"));
        assert!(!is_release_pr("release: v1.0.0")); // wrong format
    }
}
