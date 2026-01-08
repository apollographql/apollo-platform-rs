//! Show dependency graph

use crate::core::services::Context;
use crate::workspace::Workspace;
use clap::Args;
use miette::Result;

#[derive(Args)]
pub struct DepsCmd {
    /// The crate to show dependencies for (or all if not specified)
    #[arg(value_name = "CRATE")]
    pub crate_name: Option<String>,

    /// Show reverse dependencies (dependents)
    #[arg(long)]
    pub reverse: bool,
}

impl DepsCmd {
    pub fn run(&self, ctx: &Context) -> Result<()> {
        let workspace = Workspace::load(ctx.workspace_root(), &*ctx.fs)?;

        if let Some(name) = &self.crate_name {
            let crate_info = workspace
                .get_crate(name)
                .ok_or_else(|| miette::miette!("Crate '{}' not found in workspace", name))?;

            if self.reverse {
                // Find crates that depend on this crate
                println!("Crates that depend on {}:", name);
                for dep_crate in workspace.crates.values() {
                    if dep_crate.internal_deps.contains_key(name) {
                        println!("  - {}", dep_crate.name);
                    }
                }
            } else {
                // Show this crate's dependencies
                println!("Dependencies of {}:", name);
                for (dep_name, state) in &crate_info.internal_deps {
                    let state_str = if state.is_unpinned() {
                        " (unpinned)"
                    } else {
                        ""
                    };
                    println!("  - {}{}", dep_name, state_str);
                }
            }
        } else {
            // Print all crates with their dependencies
            let mut crates: Vec<_> = workspace.crates.values().collect();
            crates.sort_by(|a, b| a.name.cmp(&b.name));

            for krate in crates {
                println!("{} v{}", krate.name, krate.version);
                for (dep_name, state) in &krate.internal_deps {
                    let state_str = if state.is_unpinned() {
                        " (unpinned)"
                    } else {
                        ""
                    };
                    println!("  - {}{}", dep_name, state_str);
                }
            }
        }

        Ok(())
    }
}
