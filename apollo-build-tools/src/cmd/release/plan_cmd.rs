//! Generate release plan

use crate::core::interactive;
use crate::plan::ReleasePlanner;
use clap::Args;
use miette::{bail, IntoDiagnostic, Result};
use std::path::Path;

#[derive(Args)]
pub struct PlanCmd {
    /// The crate to release (interactive selection if not specified)
    #[arg(value_name = "CRATE")]
    pub crate_name: Option<String>,

    /// Include dependents in the release plan
    #[arg(long, default_value = "true")]
    pub cascade: bool,

    /// Output format (text, json)
    #[arg(long, default_value = "text")]
    pub format: String,
}

impl PlanCmd {
    pub fn run(&self, workspace_root: &Path) -> Result<()> {
        let crate_name = match &self.crate_name {
            Some(name) => name.clone(),
            None => match interactive::select_crate(workspace_root)? {
                Some(name) => name,
                None => bail!("No crate specified. Usage: release plan <CRATE>"),
            },
        };

        let planner = ReleasePlanner::new(workspace_root)?;
        let release_plan = planner.create_plan(&crate_name, self.cascade)?;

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
