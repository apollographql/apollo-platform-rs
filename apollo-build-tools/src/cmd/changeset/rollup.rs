//! Roll up changelog entries into CHANGELOG.md

use crate::changelog_rollup::ChangelogRollup;
use crate::core::interactive;
use crate::core::services::Context;
use crate::workspace::Workspace;
use clap::Args;
use miette::{Result, bail};

#[derive(Args)]
pub struct RollupCmd {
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
    pub fn run(&self, ctx: &Context) -> Result<()> {
        let workspace_root = ctx.workspace_root();
        let crate_name = match &self.crate_name {
            Some(name) => name.clone(),
            None => match interactive::select_crate(workspace_root, &*ctx.fs)? {
                Some(name) => name,
                None => bail!("No crate specified. Usage: changeset rollup <CRATE>"),
            },
        };

        // Validate crate exists and get its path
        let workspace = Workspace::load(workspace_root, &*ctx.fs)?;
        let crate_info = workspace
            .get_crate(&crate_name)
            .ok_or_else(|| miette::miette!("Crate '{}' not found in workspace", crate_name))?;
        let full_crate_path = workspace_root.join(&crate_info.path);

        let rollup = ChangelogRollup::new(workspace_root, ctx.github_repo.as_deref());
        let result = rollup.rollup(&full_crate_path, &self.version, self.dry_run, &*ctx.fs)?;

        if self.dry_run {
            println!("{result}");
        }

        Ok(())
    }
}
