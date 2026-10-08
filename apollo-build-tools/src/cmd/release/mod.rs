//! Release management commands

#[cfg(test)]
mod merge_back_tests;
#[cfg(test)]
mod workflow_tests;

mod abort;
mod branch_releases;
mod cargo_publish;
mod finish;
mod github_output;
mod github_release;
pub(crate) mod manifest;
mod migrate_to_crates_io;
pub(crate) mod names;
mod plan_cmd;
mod publish_external_deps;
mod rc;
mod rc_create;
mod rc_tag;
mod reconcile;
mod slack_message;
mod start;
mod tag;
mod update;

use abort::AbortCmd;
use branch_releases::BranchReleasesCmd;
use cargo_publish::CargoPublishCmd;
use finish::FinishCmd;
use migrate_to_crates_io::MigrateToCratesIoCmd;
use plan_cmd::PlanCmd;
use rc::RcCmd;
use start::StartCmd;

pub(crate) use start::ReleaseBranchInfo;

use github_release::GithubReleaseCmd;
use publish_external_deps::PublishExternalDepsCmd;
use rc_create::RcCreateCmd;
use rc_tag::RcTagCmd;
use reconcile::ReconcileCmd;
use slack_message::SlackMessageCmd;
use tag::TagCmd;
use update::UpdateCmd;

use crate::services::Context;
use clap::Subcommand;
use miette::Result;

#[derive(Subcommand)]
pub(crate) enum ReleaseCommands {
    /// Preview the release plan for a crate
    Plan(PlanCmd),
    /// Start a new release (creates release branch, CI creates final branch and PR)
    Start(StartCmd),
    /// Create an RC release for testing
    Rc(RcCmd),
    /// Create RC branch with version updates (CI only)
    #[command(hide = true)]
    RcCreate(RcCreateCmd),
    /// Create and push RC tags (CI only)
    #[command(hide = true)]
    RcTag(RcTagCmd),
    /// Finish a release by triggering the publish workflow
    Finish(FinishCmd),
    /// Abort an in-progress release by deleting all associated branches
    Abort(AbortCmd),
    /// Update final branch from release branch (CI only)
    #[command(hide = true)]
    Update(UpdateCmd),
    /// Publish external git dependencies to registry (CI only)
    #[command(hide = true)]
    PublishExternalDeps(PublishExternalDepsCmd),
    /// Read releases from the final PR for a release branch (CI only)
    #[command(hide = true)]
    BranchReleases(BranchReleasesCmd),
    /// Create and push release tags (CI only)
    #[command(hide = true)]
    Tag(TagCmd),
    /// Publish all workspace crates to crates.io (one-time migration)
    MigrateToCratesIo(MigrateToCratesIoCmd),
    /// Publish crates to cargo registry (CI only)
    #[command(hide = true)]
    CargoPublish(CargoPublishCmd),
    /// Create GitHub releases for tagged crates (CI only)
    #[command(hide = true)]
    GithubRelease(GithubReleaseCmd),
    /// Generate Slack notification message for a release (CI only)
    #[command(hide = true)]
    SlackMessage(SlackMessageCmd),
    /// Create reconciliation PR to merge release branch into main (CI only)
    #[command(hide = true)]
    Reconcile(ReconcileCmd),
}

impl ReleaseCommands {
    pub(crate) fn run(&self, ctx: &Context) -> Result<()> {
        match self {
            Self::Plan(cmd) => cmd.run(ctx),
            Self::Start(cmd) => cmd.run(ctx),
            Self::Rc(cmd) => cmd.run(ctx),
            Self::RcCreate(cmd) => cmd.run(ctx),
            Self::RcTag(cmd) => cmd.run(ctx),
            Self::Finish(cmd) => cmd.run(ctx),
            Self::Abort(cmd) => cmd.run(ctx),
            Self::Update(cmd) => cmd.run(ctx),
            Self::PublishExternalDeps(cmd) => cmd.run(ctx),
            Self::BranchReleases(cmd) => cmd.run(ctx),
            Self::Tag(cmd) => cmd.run(ctx),
            Self::MigrateToCratesIo(cmd) => cmd.run(ctx),
            Self::CargoPublish(cmd) => cmd.run(ctx),
            Self::GithubRelease(cmd) => cmd.run(ctx),
            Self::SlackMessage(cmd) => cmd.run(ctx),
            Self::Reconcile(cmd) => cmd.run(ctx),
        }
    }
}
