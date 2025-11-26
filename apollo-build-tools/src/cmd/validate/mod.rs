//! Validation commands

mod commits;

pub use commits::CommitsCmd;

use clap::Subcommand;
use miette::Result;
use std::path::Path;

#[derive(Subcommand)]
pub enum ValidateCommands {
    /// Validate commits for conventional commit format
    Commits(CommitsCmd),
}

impl ValidateCommands {
    pub fn run(&self, workspace_root: &Path) -> Result<()> {
        match self {
            Self::Commits(cmd) => cmd.run(workspace_root),
        }
    }
}
