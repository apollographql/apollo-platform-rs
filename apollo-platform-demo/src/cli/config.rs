//! Configuration introspection commands.
//!
//! The `config schema` command exports the JSON Schema for the configuration. This is useful for:
//! - IDE autocompletion in config files (with YAML/JSON schema support)
//! - Documentation generation
//! - Validation tooling

use clap::Subcommand;
use miette::Result;

use crate::config::Config;

#[derive(Subcommand)]
pub enum ConfigCommand {
    /// Print the JSON schema for the configuration
    Schema,
}

impl ConfigCommand {
    pub fn run(self) -> Result<()> {
        match self {
            Self::Schema => {
                // `export_json_schema` generates a schema from the `#[configuration]` types.
                let schema = apollo_configuration::export_json_schema::<Config>();
                println!("{}", serde_json::to_string_pretty(&schema).unwrap());
                Ok(())
            }
        }
    }
}
