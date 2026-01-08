//! Preview changelog rollup

use crate::changelog_rollup::ChangelogRollup;
use crate::core::interactive;
use crate::core::services::Context;
use crate::workspace::Workspace;
use clap::Args;
use miette::{Result, bail};

#[derive(Args)]
pub struct PreviewCmd {
    /// Name of the crate (interactive selection if not specified)
    #[arg(value_name = "CRATE")]
    pub crate_name: Option<String>,

    /// Version for the changelog header
    #[arg(long, default_value = "Unreleased")]
    pub version: String,
}

impl PreviewCmd {
    pub fn run(&self, ctx: &Context) -> Result<()> {
        let workspace_root = ctx.workspace_root();
        let crate_name = match &self.crate_name {
            Some(name) => name.clone(),
            None => match interactive::select_crate(workspace_root, &*ctx.fs)? {
                Some(name) => name,
                None => bail!("No crate specified. Usage: changeset preview <CRATE>"),
            },
        };

        // Validate crate exists and get its path
        let workspace = Workspace::load(workspace_root, &*ctx.fs)?;
        let crate_info = workspace
            .get_crate(&crate_name)
            .ok_or_else(|| miette::miette!("Crate '{}' not found in workspace", crate_name))?;
        let full_crate_path = workspace_root.join(&crate_info.path);

        let rollup = ChangelogRollup::new(workspace_root, ctx.github_repo.as_deref());
        let preview = rollup.preview(&full_crate_path, &self.version, &*ctx.fs)?;
        println!("{preview}");
        Ok(())
    }
}
