//! Generate release plan

use crate::release_plan::create_release_plan;
use crate::services::Context;
use crate::support::interactive;
use crate::workspace::Workspace;
use clap::Args;
use miette::{IntoDiagnostic, Result, bail};

#[derive(Args)]
pub(crate) struct PlanCmd {
    /// The crate to release (interactive selection if not specified)
    #[arg(value_name = "CRATE")]
    pub crate_name: Option<String>,

    /// Output format (text, json)
    #[arg(long, default_value = "text")]
    pub format: String,
}

impl PlanCmd {
    pub(crate) fn run(&self, ctx: &Context) -> Result<()> {
        let workspace_root = ctx.workspace_root();
        let crate_name = match &self.crate_name {
            Some(name) => name.clone(),
            None => match interactive::select_crate(workspace_root, &*ctx.fs)? {
                Some(name) => name,
                None => bail!("No crate specified. Usage: release plan <CRATE>"),
            },
        };

        let workspace = Workspace::load_with_context(ctx)?;
        let release_plan = create_release_plan(&workspace, &crate_name)?;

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
