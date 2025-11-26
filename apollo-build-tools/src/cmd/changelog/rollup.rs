//! Roll up changelog entries into CHANGELOG.md

use crate::changelog_rollup::ChangelogRollup;
use clap::Args;
use miette::Result;
use std::path::Path;

#[derive(Args)]
pub struct RollupCmd {
    /// Path to the crate (e.g., "apollo-errors-rs")
    #[arg(value_name = "CRATE_PATH")]
    pub crate_path: String,

    /// Version for the changelog header (e.g., "1.0.0")
    #[arg(long)]
    pub version: String,

    /// Perform a dry run without making changes
    #[arg(long)]
    pub dry_run: bool,
}

impl RollupCmd {
    pub fn run(&self, workspace_root: &Path) -> Result<()> {
        let rollup = ChangelogRollup::new(workspace_root);
        let result = rollup.rollup(
            Path::new(&self.crate_path),
            &self.version,
            self.dry_run,
        )?;

        if self.dry_run {
            println!("{result}");
        }

        Ok(())
    }
}
