//! Validate that no workspace crate depends on itself

use crate::services::Context;
use crate::support::self_dependency::validate_no_self_dependencies;
use clap::Args;
use miette::Result;

/// Validate that no workspace crate lists itself as a dependency
///
/// Run in CI so a self-dependency fails on the PR that adds it, not part way through a release.
#[derive(Args)]
pub(crate) struct SelfDependenciesCmd {}

impl SelfDependenciesCmd {
    pub(crate) fn run(&self, ctx: &Context) -> Result<()> {
        validate_no_self_dependencies(&*ctx.metadata)?;
        println!("No workspace crate depends on itself.");
        Ok(())
    }
}
