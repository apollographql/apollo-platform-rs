//! Release management commands

mod breaking;
mod execute;
mod plan_cmd;

pub use breaking::CheckBreakingCmd;
pub use execute::ExecuteCmd;
pub use plan_cmd::PlanCmd;

use clap::Subcommand;
use miette::Result;
use std::path::Path;

#[derive(Subcommand)]
pub enum ReleaseCommands {
    /// Generate a release plan for a crate
    Plan(PlanCmd),
    /// Execute a release (update versions, create tags)
    Execute(ExecuteCmd),
    /// Check if breaking changes are properly marked
    CheckBreaking(CheckBreakingCmd),
}

impl ReleaseCommands {
    pub fn run(&self, workspace_root: &Path) -> Result<()> {
        match self {
            Self::Plan(cmd) => cmd.run(workspace_root),
            Self::Execute(cmd) => cmd.run(workspace_root),
            Self::CheckBreaking(cmd) => cmd.run(workspace_root),
        }
    }
}
