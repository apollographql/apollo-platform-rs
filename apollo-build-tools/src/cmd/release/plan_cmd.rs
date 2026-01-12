//! Generate release plan

use crate::core::interactive;
use crate::core::services::Context;
use crate::release_plan::create_release_plan;
use crate::workspace::Workspace;
use clap::Args;
use miette::{bail, IntoDiagnostic, Result};

#[derive(Args)]
pub struct PlanCmd {
    /// The crate to release (interactive selection if not specified)
    #[arg(value_name = "CRATE")]
    pub crate_name: Option<String>,

    /// Output format (text, json)
    #[arg(long, default_value = "text")]
    pub format: String,
}

impl PlanCmd {
    pub fn run(&self, ctx: &Context) -> Result<()> {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_plan_cmd_default_format() {
        let cmd = PlanCmd {
            crate_name: Some("my-crate".to_string()),
            format: "text".to_string(),
        };
        assert_eq!(cmd.format, "text");
    }

    #[test]
    fn test_plan_cmd_json_format() {
        let cmd = PlanCmd {
            crate_name: Some("my-crate".to_string()),
            format: "json".to_string(),
        };
        assert_eq!(cmd.format, "json");
    }

    #[test]
    fn test_plan_cmd_with_crate_name() {
        let cmd = PlanCmd {
            crate_name: Some("apollo-errors".to_string()),
            format: "text".to_string(),
        };
        assert_eq!(cmd.crate_name, Some("apollo-errors".to_string()));
    }

    #[test]
    fn test_plan_cmd_no_crate_name() {
        let cmd = PlanCmd {
            crate_name: None,
            format: "text".to_string(),
        };
        assert!(cmd.crate_name.is_none());
    }
}
