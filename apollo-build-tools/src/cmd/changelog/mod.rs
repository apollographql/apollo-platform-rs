//! Changelog management commands

mod preview;
mod rollup;

pub use preview::PreviewCmd;
pub use rollup::RollupCmd;

use clap::Subcommand;
use miette::Result;
use std::path::Path;

#[derive(Subcommand)]
pub enum ChangelogCommands {
    /// Preview changelog (what it will look like after rollup)
    Preview(PreviewCmd),
    /// Roll up changesets into CHANGELOG.md
    Rollup(RollupCmd),
}

impl ChangelogCommands {
    pub fn run(&self, workspace_root: &Path) -> Result<()> {
        match self {
            Self::Preview(cmd) => cmd.run(workspace_root),
            Self::Rollup(cmd) => cmd.run(workspace_root),
        }
    }
}
