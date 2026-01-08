//! Pull request management commands

mod create;

use create::CreateCmd;

use crate::core::services::Context;
use clap::Subcommand;
use miette::Result;

#[derive(Subcommand)]
pub enum PrCommands {
    /// Create a PR with AI-generated conventional commit title
    Create(CreateCmd),
}

impl PrCommands {
    pub fn run(&self, ctx: &Context) -> Result<()> {
        match self {
            Self::Create(cmd) => cmd.run(ctx),
        }
    }
}
