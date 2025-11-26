//! Changelog management commands

mod generate;
mod list;
mod preview;
mod rollup;

pub use generate::GenerateCmd;
pub use list::ListCmd;
pub use preview::PreviewCmd;
pub use rollup::RollupCmd;

use clap::Subcommand;
use miette::Result;
use std::path::Path;

#[derive(Subcommand)]
pub enum ChangelogCommands {
    /// Generate a changelog entry using AI
    Generate(GenerateCmd),
    /// List pending changelog entries
    List(ListCmd),
    /// Preview changelog rollup
    Preview(PreviewCmd),
    /// Roll up changelog entries into CHANGELOG.md
    Rollup(RollupCmd),
}

impl ChangelogCommands {
    pub fn run(&self, workspace_root: &Path) -> Result<()> {
        match self {
            Self::Generate(cmd) => cmd.run(workspace_root),
            Self::List(cmd) => cmd.run(workspace_root),
            Self::Preview(cmd) => cmd.run(workspace_root),
            Self::Rollup(cmd) => cmd.run(workspace_root),
        }
    }
}
