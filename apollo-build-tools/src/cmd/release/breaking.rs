//! Check breaking changes

use crate::plan::ReleasePlanner;
use clap::Args;
use miette::Result;
use std::path::Path;

#[derive(Args)]
pub struct CheckBreakingCmd {
    /// The crate to check
    #[arg(value_name = "CRATE")]
    pub crate_name: String,

    /// Base ref to compare against (default: last tag)
    #[arg(long)]
    pub base: Option<String>,
}

impl CheckBreakingCmd {
    pub fn run(&self, workspace_root: &Path) -> Result<()> {
        let planner = ReleasePlanner::new(workspace_root)?;
        planner.check_breaking_changes(&self.crate_name, self.base.as_deref())?;
        Ok(())
    }
}
