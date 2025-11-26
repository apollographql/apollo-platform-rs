//! Interactive crate selection for shell integration

use crate::core::interactive;
use clap::Args;
use miette::{bail, Result};
use std::path::Path;

#[derive(Args)]
pub struct SelectCmd;

impl SelectCmd {
    pub fn run(&self, workspace_root: &Path) -> Result<()> {
        match interactive::select_crate(workspace_root)? {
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
    pub fn run(&self, workspace_root: &Path) -> Result<()> {
        match interactive::select_crate_path(workspace_root)? {
            Some(path) => {
                print!("{}", path);
                Ok(())
            }
            None => bail!("No crate selected"),
        }
    }
}
