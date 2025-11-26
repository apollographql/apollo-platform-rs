//! Changeset management commands

mod list;
mod new;
mod preview;
mod rollup;

pub use list::ListCmd;
pub use new::NewCmd;
pub use preview::PreviewCmd;
pub use rollup::RollupCmd;

use clap::Subcommand;
use miette::Result;
use std::path::Path;

#[derive(Subcommand)]
pub enum ChangesetCommands {
    /// Create a new changeset file using AI
    New(NewCmd),
    /// List pending changesets
    List(ListCmd),
    /// Preview what the changelog will look like after rollup
    Preview(PreviewCmd),
    /// Roll up changesets into CHANGELOG.md (CI only)
    #[command(hide = true)]
    Rollup(RollupCmd),
}

impl ChangesetCommands {
    pub fn run(&self, workspace_root: &Path) -> Result<()> {
        match self {
            Self::New(cmd) => cmd.run(workspace_root),
            Self::List(cmd) => cmd.run(workspace_root),
            Self::Preview(cmd) => cmd.run(workspace_root),
            Self::Rollup(cmd) => cmd.run(workspace_root),
        }
    }
}
