//! Information and introspection commands

mod changelog;
mod crates;
mod deps;
mod select;

pub(crate) use changelog::extract_version_section;
use changelog::ChangelogCmd;
use crates::CratesCmd;
use deps::DepsCmd;
use select::{SelectCmd, SelectPathCmd};

use clap::Subcommand;
use miette::Result;
use std::path::Path;

#[derive(Subcommand)]
pub enum InfoCommands {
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
    pub fn run(&self, workspace_root: &Path) -> Result<()> {
        match self {
            Self::Crates(cmd) => cmd.run(workspace_root),
            Self::Deps(cmd) => cmd.run(workspace_root),
            Self::Changelog(cmd) => cmd.run(workspace_root),
            Self::Select(cmd) => cmd.run(workspace_root),
            Self::SelectPath(cmd) => cmd.run(workspace_root),
        }
    }
}
