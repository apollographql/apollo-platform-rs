//! Validate PR title, body, and changeset
//!
//! This combines the previous `pr validate title`, `pr validate body`, and
//! `pr validate changeset` commands into a single unified command.

mod body;
mod changeset;
mod title;

use crate::core::github::PrInfo;
use crate::core::services::Context;
use clap::Args;
use miette::{IntoDiagnostic, Result, bail};

#[derive(Args)]
pub struct PrCmd {
    /// PR number to validate (uses current branch's PR if not specified)
    #[arg(value_name = "PR_NUMBER")]
    pub pr_number: Option<u32>,

    /// Path to the crate being changed (for semver checking)
    #[arg(long)]
    pub crate_path: Option<String>,

    /// Validate PR title (conventional commit format)
    #[arg(long)]
    pub title: bool,

    /// Validate PR body (required sections)
    #[arg(long)]
    pub body: bool,

    /// Validate changeset files exist for changed crates
    #[arg(long)]
    pub changesets: bool,

    /// Validate no unprocessed changesets remain (for release PRs)
    #[arg(long)]
    pub no_unprocessed_changesets: bool,
}

impl PrCmd {
    pub fn run(&self, ctx: &Context) -> Result<()> {
        // Require at least one validation flag
        if !self.title && !self.body && !self.changesets && !self.no_unprocessed_changesets {
            bail!(
                "No validation flags specified. Use one or more of:\n  \
                 --title        Validate PR title (conventional commit format)\n  \
                 --body         Validate PR body (required sections)\n  \
                 --changesets   Validate changeset files exist for changed crates\n  \
                 --no-unprocessed-changesets  Validate no unprocessed changesets remain"
            );
        }

        let pr_info = get_pr_info(ctx, self.pr_number)?;

        println!("Validating PR #{}: {}", pr_info.number, pr_info.title);
        println!();

        let check_title = self.title;
        let check_body = self.body;
        let check_changesets = self.changesets;
        let check_no_unprocessed = self.no_unprocessed_changesets;

        let mut all_passed = true;

        // Title validation
        if check_title {
            match title::validate(&self.crate_path, ctx, &pr_info) {
                Ok(()) => println!("Title validation passed\n"),
                Err(e) => {
                    all_passed = false;
                    eprintln!("Title validation failed: {}\n", e);
                }
            }
        }

        // Body validation
        if check_body {
            match body::validate(&*ctx.fs, &pr_info) {
                Ok(()) => println!("Body validation passed\n"),
                Err(e) => {
                    all_passed = false;
                    eprintln!("Body validation failed: {}\n", e);
                }
            }
        }

        // Changeset validation (ensure changesets exist for changed crates)
        if check_changesets {
            match changeset::validate(ctx, &pr_info) {
                Ok(()) => println!("Changeset validation passed\n"),
                Err(e) => {
                    all_passed = false;
                    eprintln!("Changeset validation failed: {}\n", e);
                }
            }
        }

        // No unprocessed changesets validation (for release PRs)
        if check_no_unprocessed {
            match changeset::validate_no_unprocessed(ctx, &pr_info) {
                Ok(()) => println!("No unprocessed changesets validation passed\n"),
                Err(e) => {
                    all_passed = false;
                    eprintln!("Unprocessed changesets validation failed: {}\n", e);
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
}

/// Fetch PR information using the context's GitHub service
fn get_pr_info(ctx: &Context, pr_number: Option<u32>) -> Result<PrInfo> {
    let json = ctx.github.pr_view(pr_number)?;
    serde_json::from_str(&json).into_diagnostic()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::services::{
        CrateMeta, FakeCargoOps, FakeFileOps, FakeGitOps, FakeGithubOps, FakeMetadataOps,
        FakeSemverOps,
    };

    fn make_pr_json(number: u32, title: &str, body: &str, base: &str) -> String {
        serde_json::json!({
            "number": number,
            "title": title,
            "body": body,
            "baseRefName": base
        })
        .to_string()
    }

    fn test_context(github: FakeGithubOps, fs: FakeFileOps, metadata: FakeMetadataOps) -> Context {
        Context::test_with_all_fakes(
            FakeGitOps::new(),
            FakeCargoOps::new(),
            github,
            fs,
            metadata,
            FakeSemverOps::new(),
        )
    }

    #[test]
    fn test_run_requires_validation_flag() {
        let cmd = PrCmd {
            pr_number: Some(123),
            crate_path: None,
            title: false,
            body: false,
            changesets: false,
            no_unprocessed_changesets: false,
        };
        let ctx = Context::test();

        let result = cmd.run(&ctx);
        assert!(result.is_err());
        let err = result.unwrap_err().to_string();
        assert!(err.contains("No validation flags specified"));
    }

    #[test]
    fn test_run_title_validation_passes() {
        let pr_json = make_pr_json(123, "feat(my-crate): add feature", "Body", "main");
        let github = FakeGithubOps::new().with_pr_view(pr_json);
        let metadata = FakeMetadataOps::new().with_crate(CrateMeta::library("my-crate", "my-crate"));

        let ctx = test_context(github, FakeFileOps::new(), metadata);
        let cmd = PrCmd {
            pr_number: Some(123),
            crate_path: None,
            title: true,
            body: false,
            changesets: false,
            no_unprocessed_changesets: false,
        };

        let result = cmd.run(&ctx);
        assert!(result.is_ok(), "Title validation should pass: {:?}", result);
    }

    #[test]
    fn test_run_title_validation_fails_invalid_format() {
        let pr_json = make_pr_json(123, "invalid title without type", "Body", "main");
        let github = FakeGithubOps::new().with_pr_view(pr_json);

        let ctx = test_context(github, FakeFileOps::new(), FakeMetadataOps::new());
        let cmd = PrCmd {
            pr_number: Some(123),
            crate_path: None,
            title: true,
            body: false,
            changesets: false,
            no_unprocessed_changesets: false,
        };

        let result = cmd.run(&ctx);
        assert!(result.is_err(), "Invalid title should fail");
    }

    #[test]
    fn test_run_body_validation_passes() {
        let body = "## Change\nWhat changed\n\n## Impact\nImpact info\n\n## Review Strategy\nHow to review";
        let pr_json = make_pr_json(123, "feat: test", body, "main");
        let github = FakeGithubOps::new().with_pr_view(pr_json);

        let ctx = test_context(github, FakeFileOps::new(), FakeMetadataOps::new());
        let cmd = PrCmd {
            pr_number: Some(123),
            crate_path: None,
            title: false,
            body: true,
            changesets: false,
            no_unprocessed_changesets: false,
        };

        let result = cmd.run(&ctx);
        assert!(result.is_ok(), "Body validation should pass: {:?}", result);
    }

    #[test]
    fn test_run_body_validation_fails_missing_sections() {
        let pr_json = make_pr_json(123, "feat: test", "No sections here", "main");
        let github = FakeGithubOps::new().with_pr_view(pr_json);

        let ctx = test_context(github, FakeFileOps::new(), FakeMetadataOps::new());
        let cmd = PrCmd {
            pr_number: Some(123),
            crate_path: None,
            title: false,
            body: true,
            changesets: false,
            no_unprocessed_changesets: false,
        };

        let result = cmd.run(&ctx);
        assert!(result.is_err(), "Missing sections should fail");
    }

    #[test]
    fn test_run_all_validations_pass() {
        let body = "## Change\nWhat changed\n\n## Impact\nImpact info\n\n## Review Strategy\nHow to review\n\n- [x] No changeset required";
        let pr_json = make_pr_json(123, "docs: update readme", body, "main");
        let github = FakeGithubOps::new().with_pr_view(pr_json);
        // No changed crates, so changeset validation passes

        let ctx = test_context(github, FakeFileOps::new(), FakeMetadataOps::new());
        let cmd = PrCmd {
            pr_number: Some(123),
            crate_path: None,
            title: true,
            body: true,
            changesets: true,
            no_unprocessed_changesets: false,
        };

        let result = cmd.run(&ctx);
        assert!(result.is_ok(), "All validations should pass: {:?}", result);
    }

    #[test]
    fn test_bypass_checkbox_checked() {
        let body = "## Description\nSome description\n\n- [x] No changeset required\n\n## More";
        assert!(changeset::has_bypass_checkbox(body));
        assert!(changeset::has_bypass_checkbox_present(body));
    }

    #[test]
    fn test_bypass_checkbox_unchecked() {
        let body = "## Description\nSome description\n\n- [ ] No changeset required\n\n## More";
        assert!(!changeset::has_bypass_checkbox(body));
        assert!(changeset::has_bypass_checkbox_present(body));
    }

    #[test]
    fn test_bypass_checkbox_missing() {
        let body = "## Description\nSome description\n\n## More";
        assert!(!changeset::has_bypass_checkbox(body));
        assert!(!changeset::has_bypass_checkbox_present(body));
    }

    #[test]
    fn test_is_dependency_update_pr() {
        assert!(changeset::is_dependency_update_pr(
            "chore(deps): update rust crate serde to v1.0.200"
        ));
        assert!(changeset::is_dependency_update_pr(
            "fix(deps): update rust crate tokio to v1.38.0"
        ));
        assert!(!changeset::is_dependency_update_pr("feat: add new feature"));
        assert!(!changeset::is_dependency_update_pr(
            "chore: update documentation"
        ));
    }

    #[test]
    fn test_is_reconciliation_pr() {
        assert!(body::is_reconciliation_pr(
            "chore(reconcile): apollo-errors v0.1.0 release"
        ));
        assert!(!body::is_reconciliation_pr("chore: reconcile something"));
        assert!(!body::is_reconciliation_pr("feat: add new feature"));
    }
}
