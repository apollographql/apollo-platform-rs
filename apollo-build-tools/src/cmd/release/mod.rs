//! Release management commands

#[cfg(test)]
mod lifecycle_tests;
#[cfg(test)]
mod merge_back_tests;
#[cfg(test)]
mod test_repo;
#[cfg(test)]
mod workflow_tests;

mod abort;
mod branches;
mod choices;
mod cleanup;
mod crates_publish;
mod external_deps;
mod github_output;
mod github_release;
mod land;
pub(crate) mod manifest;
mod manifest_cmd;
mod merge_back;
pub(crate) mod names;
mod notify;
mod plan_cmd;
mod prep;
mod rc;
mod rc_build;
mod rc_tag;
mod ship;
mod start;
mod tag;

use abort::AbortCmd;
use cleanup::CleanupCmd;
use crates_publish::CratesPublishCmd;
use external_deps::ExternalDepsCmd;
use github_release::GithubReleaseCmd;
use land::LandCmd;
use manifest_cmd::ManifestCmd;
use merge_back::MergeBackCmd;
use notify::NotifyCmd;
use plan_cmd::PlanCmd;
use prep::PrepCmd;
use rc::RcCmd;
use rc_build::RcBuildCmd;
use rc_tag::RcTagCmd;
use ship::ShipCmd;
use start::StartCmd;
use tag::TagCmd;

pub(crate) use start::ReleaseBranchInfo;

use crate::services::Context;
use clap::Subcommand;
use miette::Result;

#[derive(Subcommand)]
pub(crate) enum ReleaseCommands {
    /// Preview the release plan for a crate
    Plan(PlanCmd),
    /// Start a new release (creates release branch, CI creates prep branch and PR)
    Start(StartCmd),
    /// Create an RC release for testing
    Rc(RcCmd),
    /// Ship a release by triggering the ship workflow
    Ship(ShipCmd),
    /// Abort an in-progress release by deleting all associated branches
    Abort(AbortCmd),
    /// Steps the release workflows run (CI only)
    #[command(subcommand, hide = true)]
    Ci(CiCommands),
}

/// The steps the release workflows run. They have no stability promise beyond
/// the workflows in the same repository.
#[derive(Subcommand)]
pub(crate) enum CiCommands {
    /// Update prep branch from release branch
    Prep(PrepCmd),
    /// Read releases from the prep PR for a release branch
    Manifest(ManifestCmd),
    /// Publish external git dependencies to registry
    ExternalDeps(ExternalDepsCmd),
    /// Create RC branch with version updates
    RcBuild(RcBuildCmd),
    /// Create and push RC tags
    RcTag(RcTagCmd),
    /// Create and push release tags
    Tag(TagCmd),
    /// Publish crates to cargo registry
    CratesPublish(CratesPublishCmd),
    /// Create GitHub releases for tagged crates
    GithubRelease(GithubReleaseCmd),
    /// Create merge-back PR to merge release branch into main
    MergeBack(MergeBackCmd),
    /// Merge the merge-back PR once its required checks pass on the release app's commit
    Land(LandCmd),
    /// Generate Slack notification message for a release
    Notify(NotifyCmd),
    /// Delete a finished release's branches once its merge-back PR has merged
    Cleanup(CleanupCmd),
}

impl ReleaseCommands {
    pub(crate) fn run(&self, ctx: &Context) -> Result<()> {
        match self {
            Self::Plan(cmd) => cmd.run(ctx),
            Self::Start(cmd) => cmd.run(ctx),
            Self::Rc(cmd) => cmd.run(ctx),
            Self::Ship(cmd) => cmd.run(ctx),
            Self::Abort(cmd) => cmd.run(ctx),
            Self::Ci(cmd) => cmd.run(ctx),
        }
    }
}

impl CiCommands {
    fn run(&self, ctx: &Context) -> Result<()> {
        match self {
            Self::Prep(cmd) => cmd.run(ctx),
            Self::Manifest(cmd) => cmd.run(ctx),
            Self::ExternalDeps(cmd) => cmd.run(ctx),
            Self::RcBuild(cmd) => cmd.run(ctx),
            Self::RcTag(cmd) => cmd.run(ctx),
            Self::Tag(cmd) => cmd.run(ctx),
            Self::CratesPublish(cmd) => cmd.run(ctx),
            Self::GithubRelease(cmd) => cmd.run(ctx),
            Self::MergeBack(cmd) => cmd.run(ctx),
            Self::Land(cmd) => cmd.run(ctx),
            Self::Notify(cmd) => cmd.run(ctx),
            Self::Cleanup(cmd) => cmd.run(ctx),
        }
    }
}
