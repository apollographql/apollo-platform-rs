//! Release management commands

mod abort;
mod patch_deps;
mod plan_cmd;
mod prepare;
mod publish;
mod rc;
mod update;

pub use abort::AbortCmd;
pub use patch_deps::PatchDepsCmd;
pub use plan_cmd::PlanCmd;
pub use prepare::PrepareCmd;
pub use publish::PublishCmd;
pub use rc::RcCmd;
pub use update::UpdateCmd;

use clap::Subcommand;
use miette::Result;
use std::path::Path;

#[derive(Subcommand)]
pub enum ReleaseCommands {
    /// Generate a release plan for a crate
    Plan(PlanCmd),
    /// Prepare a release (creates release branch, CI creates RC + final branches and PR)
    Prepare(PrepareCmd),
    /// Update RC and final branches from current release branch state (CI-driven)
    Update(UpdateCmd),
    /// Tag an RC release (triggers CI to publish)
    Rc(RcCmd),
    /// Tag and publish a final release (CI-driven)
    Publish(PublishCmd),
    /// Abort an in-progress release by deleting all associated branches
    Abort(AbortCmd),
    /// Temporarily patch git+tag deps to local paths for CI (CI-driven)
    PatchDeps(PatchDepsCmd),
}

impl ReleaseCommands {
    pub fn run(&self, workspace_root: &Path) -> Result<()> {
        match self {
            Self::Plan(cmd) => cmd.run(workspace_root),
            Self::Prepare(cmd) => cmd.run(workspace_root),
            Self::Update(cmd) => cmd.run(workspace_root),
            Self::Rc(cmd) => cmd.run(workspace_root),
            Self::Publish(cmd) => cmd.run(workspace_root),
            Self::Abort(cmd) => cmd.run(workspace_root),
            Self::PatchDeps(cmd) => cmd.run(workspace_root),
        }
    }
}
