//! Validation commands

mod commits;
mod licenses;
mod pr;
mod self_dependencies;

use commits::CommitsCmd;
use licenses::LicensesCmd;
use pr::PrCmd;
use self_dependencies::SelfDependenciesCmd;

use crate::services::Context;
use clap::Subcommand;
use miette::Result;

#[derive(Subcommand)]
pub(crate) enum CheckCommands {
    /// Validate commits follow conventional commit format
    Commits(CommitsCmd),
    /// Validate PR title, body, and changeset
    Pr(PrCmd),
    /// Validate publishable crates carry the expected LICENSE
    Licenses(LicensesCmd),
    /// Validate no workspace crate depends on itself
    SelfDependencies(SelfDependenciesCmd),
}

impl CheckCommands {
    pub(crate) fn run(&self, ctx: &Context) -> Result<()> {
        match self {
            Self::Commits(cmd) => cmd.run(ctx),
            Self::Pr(cmd) => cmd.run(ctx),
            Self::Licenses(cmd) => cmd.run(ctx),
            Self::SelfDependencies(cmd) => cmd.run(ctx),
        }
    }
}
