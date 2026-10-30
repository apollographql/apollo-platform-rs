//! `policy apply`

use crate::policy::{self, Api, Plan, RepositoryFile, repo};
use crate::services::Context;
use crate::support::interactive::{Interactivity, MissingAnswers};
use clap::Args;
use miette::{Result, bail};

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
        let confirm = || Interactivity::Prompt.confirm("Make these changes?", false);
        let confirm: Option<Confirm> = Interactivity::detect(ctx, self.yes)
            .can_prompt()
            .then_some(&confirm);
        self.apply(ctx, confirm)
    }

    /// `confirm` is `None` when the run can't ask.
    fn apply(&self, ctx: &Context, confirm: Option<Confirm>) -> Result<i32> {
        if ctx.ci.enabled {
            bail!(
                "policy apply doesn't run in CI, so no CI credential can change the repository's rules. Run it locally with an admin's gh login."
            );
        }
        let file = RepositoryFile::load(ctx.workspace_root(), ctx.fs.as_ref())?;
        let api = Api::new(ctx.github.as_ref(), repo(ctx));
        let plan = Plan::new(&file, policy::compare(&file, &api)?, self.prune, &api)?;
        eprint!("{plan}");
        if plan.is_empty() || self.dry_run {
            return Ok(0);
        }
        if !self.yes {
            let Some(confirm) = confirm else {
                return Err(MissingAnswers::required("--yes").into());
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
        eprintln!("Applied.");
        Ok(0)
    }
}

#[cfg(test)]
mod tests;
