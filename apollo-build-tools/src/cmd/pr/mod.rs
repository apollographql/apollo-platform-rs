//! Pull request management commands

mod create;
mod validate;

pub use create::CreateCmd;
pub use validate::ValidateCommands;

use clap::Subcommand;
use miette::Result;
use std::path::Path;

#[derive(Subcommand)]
pub enum PrCommands {
    /// Create a PR with AI-generated conventional commit title
    Create(CreateCmd),

    /// Validate PR title and body
    #[command(subcommand)]
    Validate(ValidateCommands),
}

impl PrCommands {
    pub fn run(&self, workspace_root: &Path) -> Result<()> {
        match self {
            Self::Create(cmd) => cmd.run(workspace_root),
            Self::Validate(cmd) => cmd.run(workspace_root),
        }
    }
}
