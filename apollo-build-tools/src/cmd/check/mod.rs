//! Validation commands

mod commits;
mod pr;

use commits::CommitsCmd;
use pr::PrCmd;

use crate::services::Context;
use clap::Subcommand;
use miette::Result;

#[derive(Subcommand)]
pub(crate) enum CheckCommands {
    /// Validate commits follow conventional commit format
    Commits(CommitsCmd),
    /// Validate PR title, body, and changeset
    Pr(PrCmd),
}

impl CheckCommands {
    pub(crate) fn run(&self, ctx: &Context) -> Result<()> {
        match self {
            Self::Commits(cmd) => cmd.run(ctx),
            Self::Pr(cmd) => cmd.run(ctx),
        }
    }
}
