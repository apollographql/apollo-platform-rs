//! List pending changelog entries

use crate::changelog_rollup::ChangelogCollector;
use crate::core::interactive;
use crate::workspace::Workspace;
use clap::Args;
use miette::{bail, Result};
use std::path::Path;

#[derive(Args)]
pub struct ListCmd {
    /// Name of the crate (interactive selection if not specified)
    #[arg(value_name = "CRATE")]
    pub crate_name: Option<String>,
}

impl ListCmd {
    pub fn run(&self, workspace_root: &Path) -> Result<()> {
        let crate_name = match &self.crate_name {
            Some(name) => name.clone(),
            None => match interactive::select_crate(workspace_root)? {
                Some(name) => name,
                None => bail!("No crate specified. Usage: changelog list <CRATE>"),
            },
        };

        // Validate crate exists and get its path
        let workspace = Workspace::load(workspace_root)?;
        let crate_info = workspace
            .get_crate(&crate_name)
            .ok_or_else(|| miette::miette!("Crate '{}' not found in workspace", crate_name))?;
        let full_crate_path = workspace_root.join(&crate_info.path);

        let collector = ChangelogCollector::new(workspace_root);
        let entries = collector.collect(&full_crate_path)?;

        if entries.is_empty() {
            println!("No pending changelog entries found.");
        } else {
            println!("Pending changelog entries ({}):\n", entries.len());
            for entry in entries {
                println!(
                    "  📄 {} ({})",
                    entry.file_path.file_name().unwrap().to_string_lossy(),
                    entry.change_type.section_title()
                );
                if let Some(ref pr) = entry.pr {
                    println!("     PR #{} by {}", pr.number, pr.authors.join(", "));
                    if pr.is_cherry_pick {
                        println!("     🍒 Cherry-picked");
                    }
                } else {
                    println!("     (uncommitted)");
                }
                println!();
            }
        }

        Ok(())
    }
}
