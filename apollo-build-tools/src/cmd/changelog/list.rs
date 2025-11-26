//! List pending changelog entries

use crate::changelog_rollup::ChangelogCollector;
use clap::Args;
use miette::Result;
use std::path::Path;

#[derive(Args)]
pub struct ListCmd {
    /// Path to the crate (e.g., "apollo-errors-rs")
    #[arg(value_name = "CRATE_PATH")]
    pub crate_path: String,
}

impl ListCmd {
    pub fn run(&self, workspace_root: &Path) -> Result<()> {
        let collector = ChangelogCollector::new(workspace_root);
        let entries = collector.collect(Path::new(&self.crate_path))?;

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
