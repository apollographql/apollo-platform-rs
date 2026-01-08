//! Changeset management commands

mod list;
mod new;
mod preview;
mod rollup;

use list::ListCmd;
use new::NewCmd;
use preview::PreviewCmd;
use rollup::RollupCmd;

use crate::core::services::Context;
use clap::Subcommand;
use miette::Result;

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
    pub fn run(&self, ctx: &Context) -> Result<()> {
        match self {
            Self::New(cmd) => cmd.run(ctx),
            Self::List(cmd) => cmd.run(ctx),
            Self::Preview(cmd) => cmd.run(ctx),
            Self::Rollup(cmd) => cmd.run(ctx),
        }
    }
}
