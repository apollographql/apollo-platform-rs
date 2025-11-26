//! Execute release

use crate::core::interactive;
use crate::plan::ReleasePlanner;
use clap::Args;
use miette::{bail, Result};
use std::path::Path;

#[derive(Args)]
pub struct ExecuteCmd {
    /// The crate to release (interactive selection if not specified)
    #[arg(value_name = "CRATE")]
    pub crate_name: Option<String>,

    /// Perform a dry run without making changes
    #[arg(long)]
    pub dry_run: bool,

    /// Skip creating git tags
    #[arg(long)]
    pub no_tags: bool,
}

impl ExecuteCmd {
    pub fn run(&self, workspace_root: &Path) -> Result<()> {
        let crate_name = match &self.crate_name {
            Some(name) => name.clone(),
            None => match interactive::select_crate(workspace_root)? {
                Some(name) => name,
                None => bail!("No crate specified. Usage: release execute <CRATE>"),
            },
        };

        let planner = ReleasePlanner::new(workspace_root)?;
        let release_plan = planner.create_plan(&crate_name, true)?;

        if self.dry_run {
            println!("Dry run - would execute the following release plan:");
            release_plan.print();
        } else {
            planner.execute_release(&release_plan, !self.no_tags)?;
        }

        Ok(())
    }
}
