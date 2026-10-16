//! Roll up changelog entries into CHANGELOG.md

use crate::changelog_rollup::ChangelogRollup;
use crate::services::Context;
use crate::support::interactive;
use crate::workspace::Workspace;
use clap::Args;
use miette::{Result, bail};

#[derive(Args)]
pub(crate) struct RollupCmd {
    /// Name of the crate (interactive selection if not specified)
    #[arg(value_name = "CRATE")]
    pub crate_name: Option<String>,

    /// Version for the changelog header (e.g., "1.0.0")
    #[arg(long)]
    pub version: String,

    /// Perform a dry run without making changes
    #[arg(long)]
    pub dry_run: bool,
}

impl RollupCmd {
    pub(crate) fn run(&self, ctx: &Context) -> Result<()> {
        let workspace_root = ctx.workspace_root();
        let crate_name = match &self.crate_name {
            Some(name) => name.clone(),
            None => match interactive::select_crate(workspace_root, &*ctx.fs)? {
                Some(name) => name,
                None => {
                    bail!("No crate specified. Usage: changeset rollup <CRATE>");
                }
            },
        };

        // Validate crate exists and get its path
        let workspace = Workspace::load_from_metadata(ctx)?;
        let crate_info = workspace
            .get_crate(&crate_name)
            .ok_or_else(|| miette::miette!("Crate '{}' not found in workspace", crate_name))?;
        let full_crate_path = workspace_root.join(&crate_info.path);

        let rollup = ChangelogRollup::new(ctx)?;
        let result = rollup.rollup(&full_crate_path, &self.version, self.dry_run, &*ctx.fs)?;

        if self.dry_run {
            println!("{result}");
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_rollup_cmd_with_crate_name() {
        let cmd = RollupCmd {
            crate_name: Some("test-crate".to_string()),
            version: "1.0.0".to_string(),
            dry_run: false,
        };

        assert_eq!(cmd.crate_name, Some("test-crate".to_string()));
        assert_eq!(cmd.version, "1.0.0");
        assert!(!cmd.dry_run);
    }

    #[test]
    fn test_rollup_cmd_dry_run() {
        let cmd = RollupCmd {
            crate_name: Some("test-crate".to_string()),
            version: "1.0.0".to_string(),
            dry_run: true,
        };

        assert!(cmd.dry_run);
    }

    #[test]
    fn test_rollup_cmd_no_crate_name() {
        let cmd = RollupCmd {
            crate_name: None,
            version: "0.2.0".to_string(),
            dry_run: false,
        };

        assert!(cmd.crate_name.is_none());
    }

    #[test]
    fn test_rollup_cmd_version_formats() {
        // Test various version formats
        let versions = ["1.0.0", "0.1.0-rc.1", "2.0.0-beta.1"];

        for v in versions {
            let cmd = RollupCmd {
                crate_name: Some("test".to_string()),
                version: v.to_string(),
                dry_run: false,
            };
            assert_eq!(cmd.version, v);
        }
    }
}
