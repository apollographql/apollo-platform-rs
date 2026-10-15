//! Finish a release
//!
//! Triggers the release-publish workflow after the final PR has been merged.

use crate::cmd::release::start::ReleaseBranchInfo;
use crate::policy;
use crate::services::Context;
use clap::Args;
use miette::{IntoDiagnostic, Result, bail};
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
        if std::io::stdin().is_terminal() {
            self.run_interactive(ctx)
        } else {
            self.run_non_interactive(ctx)
        }
    }

    fn run_interactive(&self, ctx: &Context) -> Result<()> {
        use cliclack::{intro, log, outro, outro_cancel, spinner};

        let branch = match &self.branch {
            Some(b) => b.clone(),
            None => match self.select_finishable_release(ctx)? {
                Some(b) => b,
                None => {
                    bail!("No branch specified. Usage: release finish <BRANCH>");
                }
            },
        };

        let info = ReleaseBranchInfo::parse(&branch)
            .ok_or_else(|| miette::miette!("Invalid release branch name: {}", branch))?;
        policy::release_preflight(ctx, &info.branch_name)?;

        intro(format!("Finish Release: {}", info.branch_name)).into_diagnostic()?;

        if self.dry_run {
            log::warning("[dry-run] No changes will be made").into_diagnostic()?;
        }

        // Check if the final PR exists and is merged
        let sp = spinner();
        sp.start("Checking PR status...");

        let final_branch = info.final_branch_name();
        let pr_state = ctx.github.pr_list_by_head(&final_branch, "all")?;

        match pr_state {
            Some(pr) => {
                if pr.merged_at.is_some() {
                    sp.stop(format!("PR #{} is merged", pr.number));

                    if self.dry_run {
                        log::info(format!(
                            "[dry-run] Would trigger release-publish workflow for {}",
                            info.branch_name
                        ))
                        .into_diagnostic()?;
                        outro("Dry run complete").into_diagnostic()?;
                    } else {
                        let sp = spinner();
                        sp.start("Triggering publish workflow...");
                        ctx.github.workflow_run(
                            "release-publish.yml",
                            &[("branch", &info.branch_name)],
                        )?;
                        sp.stop("Workflow triggered");

                        let actions_url = ctx
                            .github
                            .repo_url()?
                            .map(|url| format!("{}/actions", url))
                            .unwrap_or_else(|| {
                                "https://github.com/<owner>/<repo>/actions".to_string()
                            });

                        let next_steps = format!(
                            "Next steps:\n\
                             │\n\
                             │  1. Monitor the workflow: {}\n\
                             │  2. After completion, merge the reconciliation PR",
                            actions_url
                        );

                        outro(next_steps).into_diagnostic()?;
                    }
                } else {
                    sp.stop(format!("PR #{} is {}", pr.number, pr.state));
                    outro_cancel(format!(
                        "Final PR #{} is not merged yet. Please merge it first.",
                        pr.number
                    ))
                    .into_diagnostic()?;
                }
            }
            None => {
                sp.stop("No PR found");
                outro_cancel(format!(
                    "No PR found for final branch '{}'. The release may not have been properly started.",
                    final_branch
                )).into_diagnostic()?;
            }
        }

        Ok(())
    }

    fn run_non_interactive(&self, ctx: &Context) -> Result<()> {
        let branch = self
            .branch
            .as_ref()
            .ok_or_else(|| miette::miette!("Branch name required in non-interactive mode"))?;

        let info = ReleaseBranchInfo::parse(branch)
            .ok_or_else(|| miette::miette!("Invalid release branch name: {}", branch))?;
        policy::release_preflight(ctx, &info.branch_name)?;

        let final_branch = info.final_branch_name();
        let pr_state = ctx.github.pr_list_by_head(&final_branch, "all")?;

        match pr_state {
            Some(pr) => {
                if pr.merged_at.is_some() {
                    println!("Final PR #{} has been merged", pr.number);

                    if self.dry_run {
                        println!(
                            "[dry-run] Would trigger release-publish workflow for {}",
                            info.branch_name
                        );
                    } else {
                        ctx.github.workflow_run(
                            "release-publish.yml",
                            &[("branch", &info.branch_name)],
                        )?;
                        println!("Release publish workflow triggered!");
                    }
                } else {
                    bail!(
                        "Final PR #{} is {} (not merged yet). \
                         Merge it first, then run this command again.",
                        pr.number,
                        pr.state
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

    /// Select a release branch that is ready to finish (has merged final PR)
    fn select_finishable_release(&self, ctx: &Context) -> Result<Option<String>> {
        use cliclack::spinner;

        let sp = spinner();
        sp.start("Checking release status...");

        let _ = ctx.git.fetch();

        let local_branches = ctx.git.branches("release/*")?;
        let remote_branches = ctx.git.remote_branches("release/*")?;

        let mut branches: HashSet<String> = HashSet::new();
        for branch in local_branches.into_iter().chain(remote_branches) {
            if !branch.ends_with("-rc") && !branch.ends_with("-final") {
                branches.insert(branch);
            }
        }

        if branches.is_empty() {
            sp.stop("No release branches found");
            bail!("No release branches found. Create one with: release start <CRATE>");
        }

        // Check status of each release
        let mut release_statuses: Vec<(String, bool, Option<u32>)> = Vec::new();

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

        sp.stop(format!("Found {} releases", release_statuses.len()));

        // Build select options
        let mut selector = cliclack::select("Select a release to finish");

        for (branch, is_merged, pr_num) in &release_statuses {
            let hint = if *is_merged {
                "✓ merged, ready to publish".to_string()
            } else if pr_num.is_some() {
                format!("PR #{} open", pr_num.unwrap())
            } else {
                "no PR".to_string()
            };
            selector = selector.item(branch.clone(), branch, hint);
        }

        let selected: String = selector.interact().into_diagnostic()?;
        Ok(Some(selected))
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

        let result = cmd.run_non_interactive(&ctx);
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
        let github = FakeGithubOps::new();
        let ctx = test_context(git, github);

        let cmd = FinishCmd {
            branch: Some("release/my-crate@1.0.0".to_string()),
            dry_run: false,
        };

        let result = cmd.run_non_interactive(&ctx);
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("No PR found"));
    }

    #[test]
    fn test_finish_fails_when_final_pr_not_merged() {
        let git = FakeGitOps::new();
        let github = FakeGithubOps::new().with_pr_state_for_head(
            "release/my-crate@1.0.0-final",
            PrState {
                number: 42,
                state: "open".to_string(),
                merged_at: None,
            },
        );
        let github_ref = github.clone();
        let ctx = test_context(git, github);

        let cmd = FinishCmd {
            branch: Some("release/my-crate@1.0.0".to_string()),
            dry_run: false,
        };

        let err = cmd.run_non_interactive(&ctx).unwrap_err().to_string();
        assert!(
            err.contains("Final PR #42 is open (not merged yet)"),
            "got: {err}"
        );
        assert!(github_ref.triggered_workflows().is_empty());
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

        let result = cmd.run_non_interactive(&ctx);
        assert!(result.is_ok());
    }

    #[test]
    fn test_finish_cmd_parses_branch() {
        let cmd = FinishCmd {
            branch: Some("release/apollo-errors@0.2.0".to_string()),
            dry_run: false,
        };

        let info = ReleaseBranchInfo::parse(cmd.branch.as_ref().unwrap()).unwrap();
        assert_eq!(info.branch_name, "release/apollo-errors@0.2.0");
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

        assert!(state.merged_at.is_some());
    }

    #[test]
    fn test_pr_state_open() {
        let state = PrState {
            number: 123,
            state: "open".to_string(),
            merged_at: None,
        };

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
