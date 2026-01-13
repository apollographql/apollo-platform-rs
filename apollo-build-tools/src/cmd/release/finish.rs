//! Finish a release
//!
//! Triggers the release-publish workflow after the final PR has been merged.

use crate::cmd::release::start::ReleaseBranchInfo;
use crate::services::Context;
use clap::Args;
use colored::Colorize;
use miette::{Result, bail};
use std::collections::HashSet;
use std::io::IsTerminal;

/// Finish a release by triggering the publish workflow
#[derive(Args)]
pub(crate) struct FinishCmd {
    /// Release branch name (e.g., release/apollo-errors@0.2.0)
    pub branch: Option<String>,

    /// Dry-run mode: show what would happen without triggering the workflow
    #[arg(long)]
    pub dry_run: bool,
}

impl FinishCmd {
    pub(crate) fn run(&self, ctx: &Context) -> Result<()> {
        let branch = match &self.branch {
            Some(b) => b.clone(),
            None => match select_finishable_release(ctx)? {
                Some(b) => b,
                None => bail!("No branch specified. Usage: release finish <BRANCH>"),
            },
        };

        let info = ReleaseBranchInfo::parse(&branch)
            .ok_or_else(|| miette::miette!("Invalid release branch name: {}", branch))?;

        if self.dry_run {
            println!(
                "{}",
                "[dry-run] Preview mode - no changes will be made".yellow()
            );
            println!();
        }

        println!("Finishing release: {}", info.branch_name.cyan());
        println!();

        // Check if the final PR exists and is merged
        let final_branch = info.final_branch_name();
        let pr_state = ctx.github.pr_list_by_head(&final_branch, "all")?;

        match pr_state {
            Some(pr) => {
                if pr.merged_at.is_some() {
                    println!("{} Final PR #{} has been merged", "✓".green(), pr.number);
                    println!();

                    if self.dry_run {
                        println!(
                            "{} Would trigger release-publish workflow for {}",
                            "[dry-run]".yellow(),
                            info.branch_name.cyan()
                        );
                    } else {
                        println!("Triggering release-publish workflow...");
                        ctx.github.workflow_run(
                            "release-publish.yml",
                            &[("branch", &info.branch_name)],
                        )?;
                        println!();
                        println!("{}", "Release publish workflow triggered!".green().bold());
                        println!();
                        println!("Next steps:");
                        let actions_url = ctx
                            .github
                            .repo_url()?
                            .map(|url| format!("{}/actions", url))
                            .unwrap_or_else(|| {
                                "https://github.com/<owner>/<repo>/actions".to_string()
                            });
                        println!("  1. Monitor the workflow at: {}", actions_url.cyan());
                        println!("  2. After completion, merge the reconciliation PR");
                    }
                } else {
                    println!(
                        "{} Final PR #{} is {} (not merged yet)",
                        "!".yellow(),
                        pr.number,
                        pr.state.yellow()
                    );
                    println!();
                    println!("The final PR must be merged before finishing the release.");
                    println!(
                        "Please merge PR #{} first, then run this command again.",
                        pr.number
                    );
                }
            }
            None => {
                bail!(
                    "No PR found for final branch '{}'. \
                     The release may not have been properly started.",
                    final_branch
                );
            }
        }

        Ok(())
    }
}

/// Select a release branch that is ready to finish (has merged final PR)
fn select_finishable_release(ctx: &Context) -> Result<Option<String>> {
    if !std::io::stdin().is_terminal() {
        return Ok(None);
    }

    // Fetch latest remote refs
    let _ = ctx.git.fetch();

    // Collect release branches from both local and remote
    let local_branches = ctx.git.branches("release/*")?;
    let remote_branches = ctx.git.remote_branches("release/*")?;

    // Combine and dedupe, filtering out -rc and -final branches
    let mut branches: HashSet<String> = HashSet::new();
    for branch in local_branches.into_iter().chain(remote_branches) {
        if !branch.ends_with("-rc") && !branch.ends_with("-final") {
            branches.insert(branch);
        }
    }

    if branches.is_empty() {
        bail!("No release branches found. Create one with: release start <CRATE>");
    }

    // Check status of each release
    let mut release_statuses: Vec<(String, bool, Option<u32>)> = Vec::new();

    println!("Checking release status...");
    println!();

    for branch in &branches {
        if let Some(info) = ReleaseBranchInfo::parse(branch) {
            let final_branch = info.final_branch_name();
            let pr_state = ctx.github.pr_list_by_head(&final_branch, "all")?;

            let (is_merged, pr_num) = match &pr_state {
                Some(pr) => (pr.merged_at.is_some(), Some(pr.number)),
                None => (false, None),
            };

            release_statuses.push((branch.clone(), is_merged, pr_num));
        }
    }

    // Sort: merged first, then by branch name
    release_statuses.sort_by(|a, b| match (a.1, b.1) {
        (true, false) => std::cmp::Ordering::Less,
        (false, true) => std::cmp::Ordering::Greater,
        _ => a.0.cmp(&b.0),
    });

    // Build display items
    let items: Vec<String> = release_statuses
        .iter()
        .map(|(branch, is_merged, pr_num)| {
            let status = if *is_merged {
                format!("{} merged", "✓".green())
            } else if pr_num.is_some() {
                format!("{} PR open", "○".yellow())
            } else {
                format!("{} no PR", "?".dimmed())
            };

            let pr_info = pr_num.map(|n| format!(" (PR #{})", n)).unwrap_or_default();

            format!("{}{} - {}", branch, pr_info, status)
        })
        .collect();

    let selection = dialoguer::FuzzySelect::new()
        .with_prompt("Select a release to finish")
        .items(&items)
        .default(0)
        .interact_opt()
        .map_err(|e| miette::miette!("Selection cancelled: {}", e))?;

    match selection {
        Some(idx) => Ok(Some(release_statuses[idx].0.clone())),
        None => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::release::start::ReleaseBranchInfo;
    use crate::services::fake::{
        FakeCargoOps, FakeFileOps, FakeGitOps, FakeGithubOps, FakeMetadataOps, FakeSemverOps,
    };
    use crate::services::{GitOps, GithubOps, PrState};

    fn test_context(git: FakeGitOps, github: FakeGithubOps) -> Context {
        Context::test_with_all_fakes(
            git,
            FakeCargoOps::new(),
            github,
            FakeFileOps::new(),
            FakeMetadataOps::new(),
            FakeSemverOps::new(),
        )
    }

    #[test]
    fn test_finish_invalid_branch_name() {
        let git = FakeGitOps::new();
        let ctx = test_context(git, FakeGithubOps::new());

        let cmd = FinishCmd {
            branch: Some("not-a-release-branch".to_string()),
            dry_run: false,
        };

        let result = cmd.run(&ctx);
        assert!(result.is_err());
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("Invalid release branch")
        );
    }

    #[test]
    fn test_finish_no_pr_found() {
        let git = FakeGitOps::new();
        // No PR state configured = no PR exists
        let github = FakeGithubOps::new();
        let ctx = test_context(git, github);

        let cmd = FinishCmd {
            branch: Some("release/my-crate@1.0.0".to_string()),
            dry_run: false,
        };

        let result = cmd.run(&ctx);
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("No PR found"));
    }

    #[test]
    fn test_finish_pr_not_merged() {
        let git = FakeGitOps::new();
        let github = FakeGithubOps::new().with_pr_state_for_head(
            "release/my-crate@1.0.0-final",
            PrState {
                number: 42,
                state: "open".to_string(),
                merged_at: None,
            },
        );
        let ctx = test_context(git, github);

        let cmd = FinishCmd {
            branch: Some("release/my-crate@1.0.0".to_string()),
            dry_run: false,
        };

        // Should succeed but print message about PR not being merged
        let result = cmd.run(&ctx);
        assert!(result.is_ok());
    }

    #[test]
    fn test_finish_dry_run_merged_pr() {
        let git = FakeGitOps::new();
        let github = FakeGithubOps::new().with_pr_state_for_head(
            "release/my-crate@1.0.0-final",
            PrState {
                number: 42,
                state: "closed".to_string(),
                merged_at: Some("2024-01-15T10:00:00Z".to_string()),
            },
        );
        let ctx = test_context(git, github);

        let cmd = FinishCmd {
            branch: Some("release/my-crate@1.0.0".to_string()),
            dry_run: true,
        };

        // Should succeed in dry-run mode without triggering workflow
        let result = cmd.run(&ctx);
        assert!(result.is_ok());
    }

    #[test]
    fn test_finish_cmd_parses_branch() {
        let cmd = FinishCmd {
            branch: Some("release/apollo-errors@0.2.0".to_string()),
            dry_run: false,
        };

        let info = ReleaseBranchInfo::parse(cmd.branch.as_ref().unwrap()).unwrap();
        assert_eq!(info.primary_crate, "apollo-errors");
        assert_eq!(info.version, semver::Version::new(0, 2, 0));
    }

    #[test]
    fn test_finish_cmd_final_branch_name() {
        let info = ReleaseBranchInfo::parse("release/apollo-errors@0.2.0").unwrap();
        let final_branch = info.final_branch_name();
        assert_eq!(final_branch, "release/apollo-errors@0.2.0-final");
    }

    #[test]
    fn test_pr_state_merged() {
        let state = PrState {
            number: 123,
            state: "closed".to_string(),
            merged_at: Some("2024-01-15T10:00:00Z".to_string()),
        };

        // PR with merged_at is merged
        assert!(state.merged_at.is_some());
    }

    #[test]
    fn test_pr_state_open() {
        let state = PrState {
            number: 123,
            state: "open".to_string(),
            merged_at: None,
        };

        // PR without merged_at is not merged
        assert!(state.merged_at.is_none());
    }

    #[test]
    fn test_fake_github_pr_list_by_head() {
        let github = FakeGithubOps::new().with_pr_state_for_head(
            "release/apollo-errors@0.2.0-final",
            PrState {
                number: 42,
                state: "closed".to_string(),
                merged_at: Some("2024-01-15T10:00:00Z".to_string()),
            },
        );

        let result = github
            .pr_list_by_head("release/apollo-errors@0.2.0-final", "all")
            .unwrap();
        assert!(result.is_some());

        let pr = result.unwrap();
        assert_eq!(pr.number, 42);
        assert!(pr.merged_at.is_some());
    }

    #[test]
    fn test_fake_github_pr_list_by_head_not_found() {
        let github = FakeGithubOps::new();

        let result = github
            .pr_list_by_head("release/nonexistent@1.0.0-final", "all")
            .unwrap();
        assert!(result.is_none());
    }

    #[test]
    fn test_fake_git_branches() {
        let git = FakeGitOps::new().with_branches(vec![
            "release/apollo-errors@0.2.0",
            "release/other-crate@1.0.0",
        ]);

        let branches = git.branches("release/*").unwrap();
        assert_eq!(branches.len(), 2);
    }
}
