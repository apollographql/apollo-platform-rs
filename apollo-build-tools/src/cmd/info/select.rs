//! Interactive crate selection for shell integration

use crate::core::interactive;
use crate::core::services::Context;
use clap::Args;
use miette::{Result, bail};

#[derive(Args)]
pub struct SelectCmd;

impl SelectCmd {
    pub fn run(&self, ctx: &Context) -> Result<()> {
        match interactive::select_crate(ctx.workspace_root(), &*ctx.fs)? {
            Some(name) => {
                print!("{}", name);
                Ok(())
            }
            None => bail!("No crate selected"),
        }
    }
}

#[derive(Args)]
pub struct SelectPathCmd;

impl SelectPathCmd {
    pub fn run(&self, ctx: &Context) -> Result<()> {
        match interactive::select_crate_path(ctx.workspace_root(), &*ctx.fs)? {
            Some(path) => {
                print!("{}", path);
                Ok(())
            }
            None => bail!("No crate selected"),
        }
    }
}
