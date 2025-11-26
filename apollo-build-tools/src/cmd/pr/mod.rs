//! Pull request management commands

mod create;

pub use create::CreateCmd;

use clap::Subcommand;
use miette::Result;
use std::path::Path;

#[derive(Subcommand)]
pub enum PrCommands {
    /// Create a PR with AI-generated conventional commit title
    Create(CreateCmd),
}

impl PrCommands {
    pub fn run(&self, workspace_root: &Path) -> Result<()> {
        match self {
            Self::Create(cmd) => cmd.run(workspace_root),
        }
    }
}
