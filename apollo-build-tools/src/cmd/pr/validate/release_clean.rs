//! Validate release PR has no unprocessed changesets
//!
//! When a release PR is created (from -final branch to release branch),
//! all changesets should have been rolled up into CHANGELOG.md.
//! If any changesets remain, it means someone accidentally cherry-picked
//! a commit directly onto the final branch instead of the release branch.

use crate::changelog_rollup::ChangelogCollector;
use crate::cmd::release::ReleaseBranchInfo;
use crate::core::{ci, github};
use crate::release_plan::create_release_plan;
use crate::workspace::Workspace;
use clap::Args;
use miette::{bail, Result};
use std::path::Path;

#[derive(Args)]
pub struct ReleaseCleanCmd {
    /// PR number to validate (uses current branch's PR if not specified)
    #[arg(value_name = "PR_NUMBER")]
    pub pr_number: Option<u32>,
}

impl ReleaseCleanCmd {
    pub fn run(&self, workspace_root: &Path) -> Result<()> {
        let pr_info = github::get_pr_info(workspace_root, self.pr_number)?;

        println!(
            "Validating release PR #{} has no unprocessed changesets",
            pr_info.number
        );

        // Check if this is a release PR (title starts with "release:")
        if !pr_info.title.starts_with("release:") {
            println!("  ✓ Not a release PR, skipping validation");
            return Ok(());
        }

        // Parse the base branch to get release info
        // base_ref() returns "origin/branch-name", so strip the prefix
        let base_ref = pr_info.base_ref();
        let branch_name = base_ref.strip_prefix("origin/").unwrap_or(&base_ref);
        let Some(info) = ReleaseBranchInfo::parse(branch_name) else {
            println!("  ✓ Base branch is not a release branch, skipping validation");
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
                    1. Cherry-pick the commit onto the release branch (e.g., `release/crate-v1.0.0`)\n\
                    2. CI will automatically update the `-final` branch with the rolled-up changelog\n\
                    3. The `-final` branch should never be modified directly",
                    details.join("\n\n")
                ),
                None,
            );

            bail!("{}", error_msg);
        }

        println!("  ✓ No unprocessed changesets found");
        ci::write_success_summary(
            "Release PR Validation Passed",
            "All changesets have been properly rolled up into CHANGELOG.md.",
        );

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn test_release_title_detection() {
        assert!("release: apollo-errors v0.1.0".starts_with("release:"));
        assert!(!"chore(release): old format".starts_with("release:"));
        assert!(!"feat: new feature".starts_with("release:"));
    }
}
