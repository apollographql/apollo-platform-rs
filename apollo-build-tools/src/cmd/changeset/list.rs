//! List pending changesets

use crate::changelog_rollup::ChangelogCollector;
use crate::core::interactive;
use crate::core::services::Context;
use crate::workspace::Workspace;
use clap::Args;
use miette::{Result, bail};

#[derive(Args)]
pub struct ListCmd {
    /// Name of the crate (interactive selection if not specified)
    #[arg(value_name = "CRATE")]
    pub crate_name: Option<String>,
}

impl ListCmd {
    pub fn run(&self, ctx: &Context) -> Result<()> {
        let workspace_root = ctx.workspace_root();
        let crate_name = match &self.crate_name {
            Some(name) => name.clone(),
            None => match interactive::select_crate(workspace_root, &*ctx.fs)? {
                Some(name) => name,
                None => bail!("No crate specified. Usage: changeset list <CRATE>"),
            },
        };

        // Validate crate exists and get its path
        let workspace = Workspace::load(workspace_root, &*ctx.fs)?;
        let crate_info = workspace
            .get_crate(&crate_name)
            .ok_or_else(|| miette::miette!("Crate '{}' not found in workspace", crate_name))?;
        let full_crate_path = workspace_root.join(&crate_info.path);

        let collector = ChangelogCollector::new(workspace_root);
        let entries = collector.collect(&full_crate_path, &*ctx.fs)?;

        if entries.is_empty() {
            println!("No pending changesets found.");
        } else {
            println!("Pending changesets ({}):\n", entries.len());
            for entry in entries {
                println!(
                    "  📄 {} ({})",
                    entry.file_path.file_name().unwrap().to_string_lossy(),
                    entry.change_type.section_title()
                );
                if let Some(ref pr) = entry.pr {
                    let authors = pr.authors.join(", ");
                    if let Some(pr_number) = pr.number {
                        println!("     PR #{} by {}", pr_number, authors);
                    } else {
                        let short_hash = &pr.commit_hash[..7.min(pr.commit_hash.len())];
                        println!("     commit {} by {}", short_hash, authors);
                    }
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
