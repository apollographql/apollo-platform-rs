//! Interactive crate selection for shell integration

use crate::services::Context;
use crate::support::interactive::{self, Interactivity};
use clap::Args;
use miette::Result;

#[derive(Args)]
pub(crate) struct SelectCmd;

impl SelectCmd {
    pub(crate) fn run(&self, ctx: &Context) -> Result<()> {
        let name = interactive::select_crate(
            Interactivity::detect(ctx, false),
            ctx.workspace_root(),
            &*ctx.fs,
        )?;
        print!("{name}");
        Ok(())
    }
}

#[derive(Args)]
pub(crate) struct SelectPathCmd;

impl SelectPathCmd {
    pub(crate) fn run(&self, ctx: &Context) -> Result<()> {
        let path = interactive::select_crate_path(
            Interactivity::detect(ctx, false),
            ctx.workspace_root(),
            &*ctx.fs,
        )?;
        print!("{path}");
        Ok(())
    }
}
