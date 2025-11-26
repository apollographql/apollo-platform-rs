//! PR validation commands

mod body;
mod title;

pub use body::BodyCmd;
pub use title::TitleCmd;

use clap::Subcommand;
use miette::Result;
use std::path::Path;

#[derive(Subcommand)]
pub enum ValidateCommands {
    /// Validate PR title follows conventional commit format
    Title(TitleCmd),

    /// Validate PR body contains required sections
    Body(BodyCmd),
}

impl ValidateCommands {
    pub fn run(&self, workspace_root: &Path) -> Result<()> {
        match self {
            Self::Title(cmd) => cmd.run(workspace_root),
            Self::Body(cmd) => cmd.run(workspace_root),
        }
    }
}
