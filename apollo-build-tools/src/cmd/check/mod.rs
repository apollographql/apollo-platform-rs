//! Validation commands

mod commits;
mod pr;

use commits::CommitsCmd;
use pr::PrCmd;

use crate::core::services::Context;
use clap::Subcommand;
use miette::Result;

#[derive(Subcommand)]
pub enum CheckCommands {
    /// Validate commits follow conventional commit format
    Commits(CommitsCmd),
    /// Validate PR title, body, and changeset
    Pr(PrCmd),
}

impl CheckCommands {
    pub fn run(&self, ctx: &Context) -> Result<()> {
        match self {
            Self::Commits(cmd) => cmd.run(ctx),
            Self::Pr(cmd) => cmd.run(ctx),
        }
    }
}
