//! Pull request management commands

mod create;

use create::CreateCmd;

use crate::services::Context;
use clap::Subcommand;
use miette::Result;

#[derive(Subcommand)]
pub(crate) enum PrCommands {
    /// Create a PR with AI-generated conventional commit title
    Create(CreateCmd),
}

impl PrCommands {
    pub(crate) fn run(&self, ctx: &Context) -> Result<()> {
        match self {
            Self::Create(cmd) => cmd.run(ctx),
        }
    }
}
