//! Workspace utility commands

mod graph;
mod list;

pub use graph::GraphCmd;
pub use list::ListCmd;

use clap::Subcommand;
use miette::Result;
use std::path::Path;

#[derive(Subcommand)]
pub enum WorkspaceCommands {
    /// List all crates in the workspace
    List(ListCmd),
    /// Show dependency graph
    Graph(GraphCmd),
}

impl WorkspaceCommands {
    pub fn run(&self, workspace_root: &Path) -> Result<()> {
        match self {
            Self::List(cmd) => cmd.run(workspace_root),
            Self::Graph(cmd) => cmd.run(workspace_root),
        }
    }
}
