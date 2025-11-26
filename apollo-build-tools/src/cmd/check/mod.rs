//! Validation commands

mod commits;
mod pr;

use commits::CommitsCmd;
use pr::PrCmd;

use clap::Subcommand;
use miette::Result;
use std::path::Path;

#[derive(Subcommand)]
pub enum CheckCommands {
    /// Validate commits follow conventional commit format
    Commits(CommitsCmd),
    /// Validate PR title, body, and changeset
    Pr(PrCmd),
}

impl CheckCommands {
    pub fn run(&self, workspace_root: &Path) -> Result<()> {
        match self {
            Self::Commits(cmd) => cmd.run(workspace_root),
            Self::Pr(cmd) => cmd.run(workspace_root),
        }
    }
}
