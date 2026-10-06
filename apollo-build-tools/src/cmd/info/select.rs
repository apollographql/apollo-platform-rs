//! Interactive crate selection for shell integration

use crate::services::Context;
use crate::support::interactive;
use clap::Args;
use miette::{Result, bail};

#[derive(Args)]
pub(crate) struct SelectCmd;

impl SelectCmd {
    pub(crate) fn run(&self, ctx: &Context) -> Result<()> {
        match interactive::select_crate(ctx.workspace_root(), &*ctx.fs)? {
            Some(name) => {
                print!("{}", name);
                Ok(())
            }
            None => {
                bail!("No crate selected");
            }
        }
    }
}

#[derive(Args)]
pub(crate) struct SelectPathCmd;

impl SelectPathCmd {
    pub(crate) fn run(&self, ctx: &Context) -> Result<()> {
        match interactive::select_crate_path(ctx.workspace_root(), &*ctx.fs)? {
            Some(path) => {
                print!("{}", path);
                Ok(())
            }
            None => {
                bail!("No crate selected");
            }
        }
    }
}
