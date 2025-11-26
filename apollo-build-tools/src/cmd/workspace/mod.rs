//! Workspace utility commands

mod graph;
mod list;
mod select;

pub use graph::GraphCmd;
pub use list::ListCmd;
pub use select::{SelectCmd, SelectPathCmd};

use clap::Subcommand;
use miette::Result;
use std::path::Path;

#[derive(Subcommand)]
pub enum WorkspaceCommands {
    /// List all crates in the workspace
    List(ListCmd),
    /// Show dependency graph
    Graph(GraphCmd),
    /// Interactively select a crate name (for shell integration)
    Select(SelectCmd),
    /// Interactively select a crate path (for shell integration)
    SelectPath(SelectPathCmd),
}

impl WorkspaceCommands {
    pub fn run(&self, workspace_root: &Path) -> Result<()> {
        match self {
            Self::List(cmd) => cmd.run(workspace_root),
            Self::Graph(cmd) => cmd.run(workspace_root),
            Self::Select(cmd) => cmd.run(workspace_root),
            Self::SelectPath(cmd) => cmd.run(workspace_root),
        }
    }
}
