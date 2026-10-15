//! `policy apply`

use super::repo;
use crate::policy::{self, Api, Plan, RepositoryFile};
use crate::services::Context;
use clap::Args;
use miette::{IntoDiagnostic, Result, bail};
use std::io::IsTerminal;

#[derive(Args)]
pub(crate) struct ApplyCmd {
    /// Print the changes without making them
    #[arg(long)]
    dry_run: bool,

    /// Make the changes without asking for confirmation
    #[arg(long)]
    yes: bool,

    /// Also delete repository rulesets that .build-tools/config.toml doesn't declare
    #[arg(long)]
    prune: bool,
}

/// Asks whether to make the changes just printed.
type Confirm<'a> = &'a dyn Fn() -> Result<bool>;

impl ApplyCmd {
    pub(super) fn run(&self, ctx: &Context) -> Result<i32> {
        let confirm = || {
            cliclack::confirm("Make these changes?")
                .initial_value(false)
                .interact()
                .into_diagnostic()
        };
        let confirm: Option<Confirm> = std::io::stdin().is_terminal().then_some(&confirm);
        self.apply(ctx, confirm)
    }

    /// `confirm` is `None` when there is no terminal to ask on.
    fn apply(&self, ctx: &Context, confirm: Option<Confirm>) -> Result<i32> {
        if ctx.ci.enabled {
            bail!(
                "policy apply doesn't run in CI, so no CI credential can change the repository's rules. Run it locally with an admin's gh login."
            );
        }
        let file = RepositoryFile::load(ctx.workspace_root(), ctx.fs.as_ref())?;
        let api = Api::new(ctx.github.as_ref(), repo(ctx));
        let plan = Plan::new(&file, policy::compare(&file, &api)?, self.prune, &api)?;
        print!("{plan}");
        if plan.is_empty() || self.dry_run {
            return Ok(0);
        }
        if !self.yes {
            let Some(confirm) = confirm else {
                bail!(
                    "policy apply asks before changing anything, and stdin isn't a terminal. Pass --yes to make the changes without asking."
                );
            };
            if !confirm()? {
                eprintln!("Nothing was changed.");
                return Ok(1);
            }
        }

        plan.apply(&api)?;
        let remaining = Plan::new(&file, policy::compare(&file, &api)?, self.prune, &api)?;
        if !remaining.is_empty() {
            bail!(
                "The repository still differs from .build-tools/config.toml after applying:\n{remaining}"
            );
        }
        println!("Applied.");
        Ok(0)
    }
}

#[cfg(test)]
mod tests;
