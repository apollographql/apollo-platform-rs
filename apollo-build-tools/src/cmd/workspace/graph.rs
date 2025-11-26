//! Show dependency graph

use crate::graph::DependencyGraph;
use clap::Args;
use miette::Result;
use std::path::Path;

#[derive(Args)]
pub struct GraphCmd {
    /// The crate to show dependencies for (or all if not specified)
    #[arg(value_name = "CRATE")]
    pub crate_name: Option<String>,

    /// Show reverse dependencies (dependents)
    #[arg(long)]
    pub reverse: bool,
}

impl GraphCmd {
    pub fn run(&self, workspace_root: &Path) -> Result<()> {
        let dep_graph = DependencyGraph::new(workspace_root)?;

        if let Some(name) = &self.crate_name {
            if self.reverse {
                let dependents = dep_graph.get_dependents(name)?;
                println!("Crates that depend on {}:", name);
                for dep in dependents {
                    println!("  - {}", dep);
                }
            } else {
                let deps = dep_graph.get_dependencies(name)?;
                println!("Dependencies of {}:", name);
                for dep in deps {
                    println!("  - {}", dep);
                }
            }
        } else {
            dep_graph.print_graph();
        }

        Ok(())
    }
}
