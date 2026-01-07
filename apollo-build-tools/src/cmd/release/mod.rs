//! Release management commands

mod abort;
mod finish;
mod github_release;
mod plan_cmd;
mod publish;
mod rc;
mod rc_create;
mod rc_tag;
mod reconcile;
mod setup_registry;
mod start;
mod update;

use abort::AbortCmd;
use finish::FinishCmd;
use plan_cmd::PlanCmd;
use rc::RcCmd;
use start::StartCmd;

pub use start::ReleaseBranchInfo;

use github_release::GithubReleaseCmd;
use publish::PublishCmd;
use rc_create::RcCreateCmd;
use rc_tag::RcTagCmd;
use reconcile::ReconcileCmd;
use setup_registry::SetupRegistryCmd;
use update::UpdateCmd;

use clap::Subcommand;
use miette::Result;
use std::path::Path;

#[derive(Subcommand)]
pub enum ReleaseCommands {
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
    /// Set up Cargo registry configuration (CI only)
    #[command(hide = true)]
    SetupRegistry(SetupRegistryCmd),
    /// Create and push release tags (CI only)
    #[command(hide = true)]
    Publish(PublishCmd),
    /// Create GitHub releases for tagged crates (CI only)
    #[command(hide = true)]
    GithubRelease(GithubReleaseCmd),
    /// Create reconciliation PR to merge release branch into main (CI only)
    #[command(hide = true)]
    Reconcile(ReconcileCmd),
}

impl ReleaseCommands {
    pub fn run(&self, workspace_root: &Path) -> Result<()> {
        match self {
            Self::Plan(cmd) => cmd.run(workspace_root),
            Self::Start(cmd) => cmd.run(workspace_root),
            Self::Rc(cmd) => cmd.run(workspace_root),
            Self::RcCreate(cmd) => cmd.run(workspace_root),
            Self::RcTag(cmd) => cmd.run(workspace_root),
            Self::Finish(cmd) => cmd.run(workspace_root),
            Self::Abort(cmd) => cmd.run(workspace_root),
            Self::Update(cmd) => cmd.run(workspace_root),
            Self::SetupRegistry(cmd) => cmd.run(workspace_root),
            Self::Publish(cmd) => cmd.run(workspace_root),
            Self::GithubRelease(cmd) => cmd.run(workspace_root),
            Self::Reconcile(cmd) => cmd.run(workspace_root),
        }
    }
}
