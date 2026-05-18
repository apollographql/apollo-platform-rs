//! Changeset management commands

mod list;
mod preview;
mod rollup;

use list::ListCmd;
use preview::PreviewCmd;
use rollup::RollupCmd;

use crate::services::Context;
use clap::Subcommand;
use miette::Result;

#[derive(Subcommand)]
pub(crate) enum ChangesetCommands {
    /// List pending changesets
    List(ListCmd),
    /// Preview what the changelog will look like after rollup
    Preview(PreviewCmd),
    /// Roll up changesets into CHANGELOG.md (CI only)
    #[command(hide = true)]
    Rollup(RollupCmd),
}

impl ChangesetCommands {
    pub(crate) fn run(&self, ctx: &Context) -> Result<()> {
        match self {
            Self::List(cmd) => cmd.run(ctx),
            Self::Preview(cmd) => cmd.run(ctx),
            Self::Rollup(cmd) => cmd.run(ctx),
        }
    }
}
