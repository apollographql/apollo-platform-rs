//! List workspace crates

use crate::graph::DependencyGraph;
use clap::Args;
use miette::{IntoDiagnostic, Result};
use std::path::Path;

#[derive(Args)]
pub struct ListCmd {
    /// Output format (text, json)
    #[arg(long, default_value = "text")]
    pub format: String,
}

impl ListCmd {
    pub fn run(&self, workspace_root: &Path) -> Result<()> {
        let dep_graph = DependencyGraph::new(workspace_root)?;
        let crates = dep_graph.list_crates();

        match self.format.as_str() {
            "json" => {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&crates).into_diagnostic()?
                );
            }
            _ => {
                for krate in crates {
                    println!("{} v{}", krate.name, krate.version);
                }
            }
        }

        Ok(())
    }
}
