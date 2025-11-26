//! Validation commands

mod commits;
mod pr;
mod release;

pub use commits::CommitsCmd;
pub use pr::PrCmd;
pub use release::ReleaseCmd;

use clap::Subcommand;
use miette::Result;
use std::path::Path;

#[derive(Subcommand)]
pub enum CheckCommands {
    /// Validate commits follow conventional commit format
    Commits(CommitsCmd),
    /// Validate PR title, body, and changeset
    Pr(PrCmd),
    /// Validate release PR has no unprocessed changesets
    Release(ReleaseCmd),
}

impl CheckCommands {
    pub fn run(&self, workspace_root: &Path) -> Result<()> {
        match self {
            Self::Commits(cmd) => cmd.run(workspace_root),
            Self::Pr(cmd) => cmd.run(workspace_root),
            Self::Release(cmd) => cmd.run(workspace_root),
        }
    }
}
