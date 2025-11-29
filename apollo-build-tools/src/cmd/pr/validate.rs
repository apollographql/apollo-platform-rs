//! PR validation commands

mod body;
mod changeset;
mod release_clean;
mod title;

pub use body::BodyCmd;
pub use changeset::ChangesetCmd;
pub use release_clean::ReleaseCleanCmd;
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

    /// Validate PR has changeset files for each changed crate
    Changeset(ChangesetCmd),

    /// Validate release PR has no unprocessed changesets
    ReleaseClean(ReleaseCleanCmd),
}

impl ValidateCommands {
    pub fn run(&self, workspace_root: &Path) -> Result<()> {
        match self {
            Self::Title(cmd) => cmd.run(workspace_root),
            Self::Body(cmd) => cmd.run(workspace_root),
            Self::Changeset(cmd) => cmd.run(workspace_root),
            Self::ReleaseClean(cmd) => cmd.run(workspace_root),
        }
    }
}
