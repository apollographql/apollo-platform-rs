//! Generate release plan

use crate::plan::ReleasePlanner;
use clap::Args;
use miette::{IntoDiagnostic, Result};
use std::path::Path;

#[derive(Args)]
pub struct PlanCmd {
    /// The crate to release
    #[arg(value_name = "CRATE")]
    pub crate_name: String,

    /// Include dependents in the release plan
    #[arg(long, default_value = "true")]
    pub cascade: bool,

    /// Output format (text, json)
    #[arg(long, default_value = "text")]
    pub format: String,
}

impl PlanCmd {
    pub fn run(&self, workspace_root: &Path) -> Result<()> {
        let planner = ReleasePlanner::new(workspace_root)?;
        let release_plan = planner.create_plan(&self.crate_name, self.cascade)?;

        match self.format.as_str() {
            "json" => {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&release_plan).into_diagnostic()?
                );
            }
            _ => {
                release_plan.print();
            }
        }

        Ok(())
    }
}
