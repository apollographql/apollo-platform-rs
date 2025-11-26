//! Execute release

use crate::plan::ReleasePlanner;
use clap::Args;
use miette::Result;
use std::path::Path;

#[derive(Args)]
pub struct ExecuteCmd {
    /// The crate to release
    #[arg(value_name = "CRATE")]
    pub crate_name: String,

    /// Perform a dry run without making changes
    #[arg(long)]
    pub dry_run: bool,

    /// Skip creating git tags
    #[arg(long)]
    pub no_tags: bool,
}

impl ExecuteCmd {
    pub fn run(&self, workspace_root: &Path) -> Result<()> {
        let planner = ReleasePlanner::new(workspace_root)?;
        let release_plan = planner.create_plan(&self.crate_name, true)?;

        if self.dry_run {
            println!("Dry run - would execute the following release plan:");
            release_plan.print();
        } else {
            planner.execute_release(&release_plan, !self.no_tags)?;
        }

        Ok(())
    }
}
