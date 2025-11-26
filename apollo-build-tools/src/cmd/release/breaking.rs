//! Check breaking changes

use crate::core::interactive;
use crate::plan::ReleasePlanner;
use clap::Args;
use miette::{bail, Result};
use std::path::Path;

#[derive(Args)]
pub struct CheckBreakingCmd {
    /// The crate to check (interactive selection if not specified)
    #[arg(value_name = "CRATE")]
    pub crate_name: Option<String>,

    /// Base ref to compare against (default: last tag)
    #[arg(long)]
    pub base: Option<String>,
}

impl CheckBreakingCmd {
    pub fn run(&self, workspace_root: &Path) -> Result<()> {
        let crate_name = match &self.crate_name {
            Some(name) => name.clone(),
            None => match interactive::select_crate(workspace_root)? {
                Some(name) => name,
                None => bail!("No crate specified. Usage: release check-breaking <CRATE>"),
            },
        };

        let planner = ReleasePlanner::new(workspace_root)?;
        planner.check_breaking_changes(&crate_name, self.base.as_deref())?;
        Ok(())
    }
}
