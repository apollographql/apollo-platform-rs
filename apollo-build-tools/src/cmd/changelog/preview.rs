//! Preview changelog rollup

use crate::changelog_rollup::ChangelogRollup;
use clap::Args;
use miette::Result;
use std::path::Path;

#[derive(Args)]
pub struct PreviewCmd {
    /// Path to the crate (e.g., "apollo-errors-rs")
    #[arg(value_name = "CRATE_PATH")]
    pub crate_path: String,

    /// Version for the changelog header
    #[arg(long, default_value = "Unreleased")]
    pub version: String,
}

impl PreviewCmd {
    pub fn run(&self, workspace_root: &Path) -> Result<()> {
        let rollup = ChangelogRollup::new(workspace_root);
        let preview = rollup.preview(Path::new(&self.crate_path), &self.version)?;
        println!("{preview}");
        Ok(())
    }
}
