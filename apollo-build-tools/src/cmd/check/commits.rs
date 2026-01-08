//! Validate commits

use crate::commits::CommitValidator;
use crate::core::services::Context;
use clap::Args;
use miette::Result;

#[derive(Args)]
pub struct CommitsCmd {
    /// Base ref to compare against
    #[arg(long, default_value = "origin/main")]
    pub base: String,
}

impl CommitsCmd {
    pub fn run(&self, ctx: &Context) -> Result<()> {
        let validator = CommitValidator::new(ctx.workspace_root())?;
        validator.validate_commits(&self.base, &*ctx.fs)?;
        println!("All commits follow conventional commit format.");
        Ok(())
    }
}
