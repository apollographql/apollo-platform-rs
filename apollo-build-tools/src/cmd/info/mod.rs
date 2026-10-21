//! Information and introspection commands

mod changelog;
mod crates;
mod deps;
mod select;

use changelog::ChangelogCmd;
pub(crate) use changelog::{extract_version_section, find_version_section};
use crates::CratesCmd;
use deps::DepsCmd;
use select::{SelectCmd, SelectPathCmd};

use crate::services::Context;
use clap::Subcommand;
use miette::Result;

#[derive(Subcommand)]
pub(crate) enum InfoCommands {
    /// List all crates in the workspace
    Crates(CratesCmd),
    /// Show dependency graph
    Deps(DepsCmd),
    /// Extract a version's section from CHANGELOG.md
    Changelog(ChangelogCmd),
    /// Interactively select a crate name (for shell integration)
    Select(SelectCmd),
    /// Interactively select a crate path (for shell integration)
    SelectPath(SelectPathCmd),
}

impl InfoCommands {
    pub(crate) fn run(&self, ctx: &Context) -> Result<()> {
        match self {
            Self::Crates(cmd) => cmd.run(ctx),
            Self::Deps(cmd) => cmd.run(ctx),
            Self::Changelog(cmd) => cmd.run(ctx),
            Self::Select(cmd) => cmd.run(ctx),
            Self::SelectPath(cmd) => cmd.run(ctx),
        }
    }
}
