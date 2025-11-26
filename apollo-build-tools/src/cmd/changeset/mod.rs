//! Changeset management commands

mod generate;
mod list;

pub use generate::GenerateCmd;
pub use list::ListCmd;

use clap::Subcommand;
use miette::Result;
use std::path::Path;

#[derive(Subcommand)]
pub enum ChangesetCommands {
    /// Generate a changeset file using AI
    Generate(GenerateCmd),
    /// List pending changesets
    List(ListCmd),
}

impl ChangesetCommands {
    pub fn run(&self, workspace_root: &Path) -> Result<()> {
        match self {
            Self::Generate(cmd) => cmd.run(workspace_root),
            Self::List(cmd) => cmd.run(workspace_root),
        }
    }
}
