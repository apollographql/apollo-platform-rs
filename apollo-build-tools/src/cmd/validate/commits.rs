//! Validate commits

use crate::commits::CommitValidator;
use clap::Args;
use miette::Result;
use std::path::Path;

#[derive(Args)]
pub struct CommitsCmd {
    /// Base ref to compare against
    #[arg(long, default_value = "origin/main")]
    pub base: String,
}

impl CommitsCmd {
    pub fn run(&self, workspace_root: &Path) -> Result<()> {
        let validator = CommitValidator::new(workspace_root)?;
        validator.validate_commits(&self.base)?;
        println!("✅ All commits follow conventional commit format.");
        Ok(())
    }
}
