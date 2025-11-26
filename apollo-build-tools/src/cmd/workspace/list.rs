//! List workspace crates

use crate::workspace::Workspace;
use clap::Args;
use miette::Result;
use std::path::Path;

#[derive(Args)]
pub struct ListCmd {
    /// Output format (text, json)
    #[arg(long, default_value = "text")]
    pub format: String,
}

impl ListCmd {
    pub fn run(&self, workspace_root: &Path) -> Result<()> {
        let workspace = Workspace::load(workspace_root)?;
        let mut crates: Vec<_> = workspace.crates.values().collect();
        crates.sort_by(|a, b| a.name.cmp(&b.name));

        match self.format.as_str() {
            "json" => {
                // Create a simple serializable format
                let crate_list: Vec<_> = crates
                    .iter()
                    .map(|c| {
                        serde_json::json!({
                            "name": c.name,
                            "version": c.version.to_string(),
                            "path": c.path.to_string_lossy(),
                        })
                    })
                    .collect();
                println!("{}", serde_json::to_string_pretty(&crate_list).unwrap());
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
