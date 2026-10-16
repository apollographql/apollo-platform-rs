//! Delete a finished release's branches once its merge-back PR has merged
//!
//! A branch is deleted only when nothing on it would be lost: every commit on it
//! is reachable from the release's tags or the trunk, or it was squash-merged
//! through a PR whose head is still the branch's head. Any other branch is kept
//! and reported with the commits nothing covers.

use crate::cmd::release::branches::{delete_branches, refuse_long_lived};
use crate::cmd::release::manifest::ReleaseManifest;
use crate::cmd::release::start::ReleaseBranchInfo;
use crate::policy::{Api, PULL_REQUESTS_READ, Read};
use crate::services::Context;
use crate::support::refusal::Refusal;
use crate::support::release_settings::{ReleaseSettings, github_repository};
use clap::Args;
use miette::{Result, bail, miette};
use semver::Version;
use std::fmt::Write;

/// Delete a finished release's branches (CI only)
///
/// Run when the merge-back PR merges. Deletes the release branch, its `-prep` and
/// `-rc` branches and the merge-back branch, keeping any that holds commits no
/// release tag covers. A branch that is already gone counts as deleted, so a second
/// run deletes nothing and succeeds.
#[derive(Args)]
pub(crate) struct CleanupCmd {
    /// Release branch name (e.g. release/jolly-farmer)
    pub branch: String,
}

/// What must cover a branch's commits before it can be deleted.
#[derive(Clone, Copy, PartialEq)]
enum Coverage {
    /// The release's final tags.
    FinalTags,
    /// The release's RC or final tags.
    RcOrFinalTags,
    /// Its most recent PR merged with the branch's current head. Squash merges
    /// never make a branch's own commits reachable, but its content is in the base.
    MergedPr,
}

struct Branch {
    name: String,
    description: &'static str,
    coverage: Coverage,
}

/// The release's tags that exist, read from its manifest.
#[derive(Default)]
struct ReleaseTags {
    finals: Vec<String>,
    rcs: Vec<String>,
}

impl CleanupCmd {
    pub(crate) fn run(&self, ctx: &Context) -> Result<()> {
        let settings = ReleaseSettings::load(ctx.workspace_root(), &*ctx.fs)?;
        refuse_long_lived(&self.branch, &settings)?;
        let info = ReleaseBranchInfo::parse(&self.branch)
            .ok_or_else(|| miette!("Invalid release branch name: {}", self.branch))?;
        ctx.git.fetch()?;

        // The release branch goes last, so a run that stops early can still read
        // the manifest from it next time.
        let branches = [
            Branch {
                name: info.reconcile_branch_name(),
                description: "merge-back branch",
                coverage: Coverage::MergedPr,
            },
            Branch {
                name: info.prep_branch_name(),
                description: "prep branch",
                coverage: Coverage::MergedPr,
            },
            Branch {
                name: info.rc_branch_name(),
                description: "RC branch",
                coverage: Coverage::RcOrFinalTags,
            },
            Branch {
                name: info.branch_name.clone(),
                description: "release branch",
                coverage: Coverage::FinalTags,
            },
        ];
        let mut present = Vec::new();
        for branch in branches {
            if let Some(head) = ctx.git.remote_branch_head(&branch.name)? {
                present.push((branch, head));
            }
        }
        if present.is_empty() {
            println!("{}'s branches are already gone.", info.branch_name);
            return Ok(());
        }

        let tags = ReleaseTags::read(ctx, &settings, &present)?;
        let repository = github_repository(ctx)?;
        let api = Api::new(&*ctx.github, &repository);
        let trunk = format!("origin/{}", settings.branches.trunk);

        let mut covered = Vec::new();
        let mut kept = Vec::new();
        for (branch, head) in &present {
            let uncovered = if branch.coverage == Coverage::MergedPr
                && merged_pr_head(&api, &repository, &branch.name)?.as_ref() == Some(head)
            {
                Vec::new()
            } else {
                let mut covering = tags.finals.clone();
                if branch.coverage == Coverage::RcOrFinalTags {
                    covering.extend(tags.rcs.iter().cloned());
                }
                covering.push(trunk.clone());
                ctx.git.commits_not_in(head, &covering)?
            };
            if uncovered.is_empty() {
                covered.push((&branch.name, branch.description));
            } else {
                kept.push((&branch.name, uncovered));
            }
        }

        for (branch, description) in &covered {
            println!("Deleting {branch} ({description})");
        }
        let (deleted, failures) = delete_branches(ctx, &covered)?;
        println!("Deleted {deleted} of {}'s branches.", info.branch_name);
        if !failures.is_empty() {
            let mut message = String::from("Couldn't delete:");
            for (branch, reason) in &failures {
                write!(message, "\n  {branch}: {reason}").expect("writing to a String");
            }
            if !kept.is_empty() {
                write!(message, "\n{}", kept_branches(ctx, &kept)?).expect("writing to a String");
            }
            bail!("{message}");
        }
        if !kept.is_empty() {
            return Err(unreleased_commits(ctx, &info, &kept)?.into());
        }
        Ok(())
    }
}

impl ReleaseTags {
    /// The tags of the release in the manifest on the release or RC branch. Both
    /// branches carry the same manifest. With neither branch left, no branch needs
    /// its tags.
    fn read(
        ctx: &Context,
        settings: &ReleaseSettings,
        present: &[(Branch, String)],
    ) -> Result<Self> {
        let mut manifest = None;
        for (branch, head) in present {
            if branch.coverage != Coverage::MergedPr {
                manifest = ReleaseManifest::read_at(&*ctx.git, head)?;
                if manifest.is_some() {
                    break;
                }
            }
        }
        let Some(manifest) = manifest else {
            return Ok(Self::default());
        };

        let crates: Vec<&str> = manifest.releases.iter().map(|r| r.name.as_str()).collect();
        let mut tags = Self::default();
        for release in &manifest.releases {
            let final_tag = settings.tags.name(&release.name, &release.version);
            if ctx.git.tag_exists(&final_tag)? {
                tags.finals.push(final_tag);
            }
            let rc_glob = settings.tags.name(
                &release.name,
                format!("{}-{}.*", release.version, settings.prerelease.identifier),
            );
            for tag in ctx.git.tags(&rc_glob)? {
                let is_rc = settings
                    .tags
                    .version(&release.name, &tag, &crates)
                    .and_then(|version| Version::parse(version).ok())
                    .and_then(|version| settings.prerelease.number(&version))
                    .is_some();
                if is_rc {
                    tags.rcs.push(tag);
                }
            }
        }
        Ok(tags)
    }
}

/// The head commit of `branch`'s most recent PR, when that PR has merged.
fn merged_pr_head(api: &Api, repository: &str, branch: &str) -> Result<Option<String>> {
    let owner = repository.split('/').next().unwrap_or_default();
    let path = format!("/pulls?head={owner}:{branch}&state=all&per_page=1");
    match api.repo(&path)? {
        Read::Found(prs) => Ok(prs
            .get(0)
            .filter(|pr| !pr["merged_at"].is_null())
            .and_then(|pr| pr["head"]["sha"].as_str())
            .map(String::from)),
        Read::NotFound | Read::Forbidden => Err(miette!(
            "Can't read the pull requests from {branch}. Cleaning up needs {PULL_REQUESTS_READ}."
        )),
    }
}

/// The refusal for branches kept because of commits no tag covers.
fn unreleased_commits(
    ctx: &Context,
    info: &ReleaseBranchInfo,
    kept: &[(&String, Vec<String>)],
) -> Result<Refusal> {
    Ok(Refusal::new(
        "unreleased_commits",
        kept_branches(ctx, kept)?,
        format!(
            "Ship these commits in a release, or discard them with `apollo-build-tools release abort {}`.",
            info.branch_name
        ),
    ))
}

/// Lists each kept branch with the commits no tag covers.
fn kept_branches(ctx: &Context, kept: &[(&String, Vec<String>)]) -> Result<String> {
    let mut message = String::from("Kept branches that hold commits no release tag covers:");
    for (branch, commits) in kept {
        write!(message, "\n  {branch}").expect("writing to a String");
        for sha in commits {
            let short = sha.get(..7).unwrap_or(sha);
            let subject = ctx.git.log_commit_subject(sha)?;
            write!(message, "\n    {short} {subject}").expect("writing to a String");
        }
    }
    Ok(message)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::release::test_repo::TestRepo;
    use crate::services::fake::{
        FakeCargoOps, FakeCommit, FakeFileOps, FakeGitOps, FakeGithubOps, FakeMetadataOps,
        FakeSemverOps,
    };
    use serde_json::json;

    const RELEASE: &str = "release/quiet-lagoon";
    const MANIFEST: &str = r#"{"branch":"release/quiet-lagoon","primary_crate":"core","version":"0.2.0","releases":[{"name":"core","version":"0.2.0"}]}"#;

    fn cleanup(git: FakeGitOps, github: FakeGithubOps, branch: &str) -> Result<()> {
        let ctx = Context::test_with_all_fakes(
            git,
            FakeCargoOps::new(),
            github,
            FakeFileOps::new(),
            FakeMetadataOps::new(),
            FakeSemverOps::new(),
        );
        CleanupCmd {
            branch: branch.to_string(),
        }
        .run(&ctx)
    }

    /// A shipped release: the release branch is at its final tag, the RC branch at
    /// its RC tag, and the prep and merge-back PRs merged with the branches' heads.
    fn shipped_release() -> (FakeGitOps, FakeGithubOps) {
        let git = FakeGitOps::new()
            .with_tags(["core@0.2.0", "core@0.2.0-rc.1"])
            .with_remote_branch_head(RELEASE, "release-head")
            .with_file_content("release-head", ".release.json", MANIFEST)
            .with_history("release-head", [("release-head", &["core@0.2.0"][..])])
            .with_remote_branch_head("release/quiet-lagoon-rc", "rc-head")
            .with_history("rc-head", [("rc-head", &["core@0.2.0-rc.1"][..])])
            .with_remote_branch_head("release/quiet-lagoon-prep", "prep-head")
            .with_remote_branch_head("reconcile/quiet-lagoon", "merge-back-head");
        let github = [
            ("release/quiet-lagoon-prep", "prep-head"),
            ("reconcile/quiet-lagoon", "merge-back-head"),
        ]
        .into_iter()
        .fold(FakeGithubOps::new(), |github, (branch, head)| {
            github.with_api_response(
                format!("repos/test/repo/pulls?head=test:{branch}&state=all&per_page=1"),
                json!([{ "merged_at": "2026-10-15T09:00:00Z", "head": { "sha": head } }]),
            )
        });
        (git, github)
    }

    fn refusal(error: miette::Report) -> Refusal {
        error.downcast::<Refusal>().expect("a refusal")
    }

    #[test]
    fn deletes_a_shipped_release_and_a_second_run_deletes_nothing() {
        let (git, github) = shipped_release();
        let git_ref = git.clone();

        cleanup(git.clone(), github.clone(), RELEASE).unwrap();
        assert!(git_ref.remote_branches_snapshot().is_empty());

        cleanup(git, github, RELEASE).unwrap();
        assert!(git_ref.remote_branches_snapshot().is_empty());
    }

    #[test]
    fn keeps_a_release_branch_with_a_commit_after_the_final_tag() {
        let (git, github) = shipped_release();
        let git = git
            .with_history(
                "release-head",
                [
                    ("9c1e4b2aa", &[][..]),
                    ("release-tagged", &["core@0.2.0"][..]),
                ],
            )
            .with_commit(
                "9c1e4b2aa",
                FakeCommit {
                    subject: "fix(core): handle zero TTL (#1331)".to_string(),
                    ..FakeCommit::default()
                },
            );
        let git_ref = git.clone();

        let refused = refusal(cleanup(git, github, RELEASE).unwrap_err());

        assert_eq!(refused.code(), "unreleased_commits");
        assert_eq!(
            refused.to_string(),
            "Kept branches that hold commits no release tag covers:\n  release/quiet-lagoon\n    9c1e4b2 fix(core): handle zero TTL (#1331)"
        );
        assert_eq!(git_ref.remote_branches_snapshot(), [RELEASE]);
    }

    #[test]
    fn keeps_a_merge_back_branch_pushed_to_after_its_pr_merged() {
        let (git, github) = shipped_release();
        let git = git
            .with_remote_branch_head("reconcile/quiet-lagoon", "maintainer-head")
            .with_history("maintainer-head", [("maintainer-head", &[][..])]);
        let git_ref = git.clone();

        let refused = refusal(cleanup(git, github, RELEASE).unwrap_err());

        assert!(refused.to_string().contains("reconcile/quiet-lagoon"));
        assert_eq!(
            git_ref.remote_branches_snapshot(),
            ["reconcile/quiet-lagoon"]
        );
    }

    #[test]
    fn keeps_an_rc_branch_rebuilt_after_its_last_rc_tag() {
        let (git, github) = shipped_release();
        let git = git.with_history(
            "rc-head",
            [
                ("untagged-rc", &[][..]),
                ("rc-tagged", &["core@0.2.0-rc.1"][..]),
            ],
        );
        let git_ref = git.clone();

        let refused = refusal(cleanup(git, github, RELEASE).unwrap_err());

        assert!(refused.to_string().contains("release/quiet-lagoon-rc"));
        assert_eq!(
            git_ref.remote_branches_snapshot(),
            ["release/quiet-lagoon-rc"]
        );
    }

    #[test]
    fn a_failed_delete_still_reports_the_branches_kept() {
        let (git, github) = shipped_release();
        let git = git
            .with_protected_remote_branches(["release/quiet-lagoon-prep"])
            .with_history(
                "rc-head",
                [
                    ("4be81d07a", &[][..]),
                    ("rc-tagged", &["core@0.2.0-rc.1"][..]),
                ],
            )
            .with_commit(
                "4be81d07a",
                FakeCommit {
                    subject: "fix(core): retry on reset (#1334)".to_string(),
                    ..FakeCommit::default()
                },
            );
        let git_ref = git.clone();

        let error = cleanup(git, github, RELEASE).unwrap_err();

        assert!(error.downcast_ref::<Refusal>().is_none());
        let message = error.to_string();
        assert!(
            message.starts_with(
                "Couldn't delete:\n  release/quiet-lagoon-prep (prep branch): remote: "
            )
        );
        assert!(message.ends_with(
            "\nKept branches that hold commits no release tag covers:\n  release/quiet-lagoon-rc\n    4be81d0 fix(core): retry on reset (#1334)"
        ));
        assert_eq!(
            git_ref.remote_branches_snapshot(),
            ["release/quiet-lagoon-prep", "release/quiet-lagoon-rc"]
        );
    }

    #[test]
    fn never_deletes_a_long_lived_line_even_by_name() {
        let git = FakeGitOps::new().with_remote_branch_head("lts/1.x", "lts-head");
        let git_ref = git.clone();

        let refused = refusal(cleanup(git, FakeGithubOps::new(), "lts/1.x").unwrap_err());

        assert_eq!(refused.code(), "long_lived_branch");
        assert_eq!(git_ref.remote_branches_snapshot(), ["lts/1.x"]);
    }

    /// Against real git: only the commit after the final tag is reported, not the
    /// trunk history under it, and the RC branch its tag covers is deleted.
    #[test]
    fn real_git_reports_only_the_commit_after_the_final_tag() {
        let repo = TestRepo::new();
        repo.write("README.md", "Shared libraries\n");
        repo.commit("docs: add readme (#1)");
        repo.git(&["push", "origin", "main"]);

        repo.git(&["checkout", "-b", RELEASE]);
        repo.write(".release.json", MANIFEST);
        repo.commit("release: core v0.2.0 (#2)");
        repo.git(&["tag", "core@0.2.0"]);
        repo.git(&["checkout", "-b", "release/quiet-lagoon-rc"]);
        repo.git(&["push", "origin", "release/quiet-lagoon-rc"]);
        repo.git(&["checkout", RELEASE]);
        repo.write("late.txt", "late\n");
        let late = repo.commit("fix(core): late fix (#3)");
        repo.git(&["push", "origin", RELEASE, "--tags"]);
        repo.git(&["checkout", "main"]);

        let error = CleanupCmd {
            branch: RELEASE.to_string(),
        }
        .run(&repo.context())
        .unwrap_err();

        assert_eq!(
            refusal(error).to_string(),
            format!(
                "Kept branches that hold commits no release tag covers:\n  {RELEASE}\n    {} fix(core): late fix (#3)",
                &late[..7]
            )
        );
        let on_origin = repo.git(&["ls-remote", "--heads", "origin"]);
        assert!(on_origin.contains(RELEASE));
        assert!(!on_origin.contains("quiet-lagoon-rc"));
    }
}
