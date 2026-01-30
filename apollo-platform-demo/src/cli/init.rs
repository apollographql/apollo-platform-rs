//! Initialize a new configuration with schema for editor autocompletion.

use std::path::PathBuf;

use apollo_errors::Error;
use clap::Args;
use miette::{Diagnostic, Result};

use crate::config::Config;

/// Example configuration template with documentation comments.
const EXAMPLE_CONFIG: &str = include_str!("config.example.yaml");

/// Errors that can occur during config initialization.
#[derive(Debug, Error, Diagnostic)]
pub(crate) enum InitError {
    #[error("file already exists: {path}")]
    #[diagnostic(
        code(init::file_exists),
        help("use --force to overwrite existing files")
    )]
    FileExists {
        #[extension]
        path: String,
    },

    #[error("failed to write {path}")]
    #[diagnostic(code(init::write_failed))]
    WriteFailed {
        #[extension]
        path: String,
        #[source]
        source: std::io::Error,
    },
}

#[derive(Args)]
pub(crate) struct InitArgs {
    /// Output directory for generated files
    #[arg(short, long, default_value = ".")]
    output: PathBuf,

    /// Config file name
    #[arg(long, default_value = "config.yaml")]
    config_name: String,

    /// Schema file name
    #[arg(long, default_value = "config.schema.json")]
    schema_name: String,

    /// Overwrite existing files without prompting
    #[arg(short, long)]
    force: bool,
}

impl InitArgs {
    pub fn run(self) -> Result<()> {
        let config_path = self.output.join(&self.config_name);
        let schema_path = self.output.join(&self.schema_name);

        // Check for existing files unless --force is set
        if !self.force {
            if config_path.exists() {
                return Err(InitError::FileExists {
                    path: config_path.display().to_string(),
                }
                .into());
            }
            if schema_path.exists() {
                return Err(InitError::FileExists {
                    path: schema_path.display().to_string(),
                }
                .into());
            }
        }

        // Generate and write schema
        let schema = apollo_configuration::export_json_schema::<Config>(); // @readme:export-schema
        let schema_json = serde_json::to_string_pretty(&schema).unwrap();
        std::fs::write(&schema_path, &schema_json).map_err(|e| InitError::WriteFailed {
            path: schema_path.display().to_string(),
            source: e,
        })?;

        // Write example config
        std::fs::write(&config_path, EXAMPLE_CONFIG).map_err(|e| InitError::WriteFailed {
            path: config_path.display().to_string(),
            source: e,
        })?;

        println!("Created {}  (JSON Schema)", schema_path.display());
        println!("Created {}  (example configuration)", config_path.display());
        println!();
        println!(
            "Open {} in VS Code with the YAML extension for autocompletion.",
            config_path.display()
        );

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn init_args(dir: &std::path::Path) -> InitArgs {
        InitArgs {
            output: dir.to_path_buf(),
            config_name: "config.yaml".to_string(),
            schema_name: "config.schema.json".to_string(),
            force: false,
        }
    }

    #[test]
    fn creates_config_and_schema_files() {
        let dir = tempfile::tempdir().unwrap();
        let args = init_args(dir.path());

        args.run().unwrap();

        let config_path = dir.path().join("config.yaml");
        let schema_path = dir.path().join("config.schema.json");

        assert!(config_path.exists(), "config.yaml should be created");
        assert!(schema_path.exists(), "config.schema.json should be created");

        // Verify config is valid YAML
        let config_content = std::fs::read_to_string(&config_path).unwrap();
        assert!(
            serde_yml::from_str::<serde_yml::Value>(&config_content).is_ok(),
            "config.yaml should be valid YAML"
        );

        // Verify schema is valid JSON
        let schema_content = std::fs::read_to_string(&schema_path).unwrap();
        let schema: serde_json::Value = serde_json::from_str(&schema_content).unwrap();
        assert!(schema.get("$schema").is_some(), "should be a JSON schema");
    }

    #[test]
    fn fails_if_config_exists() {
        let dir = tempfile::tempdir().unwrap();
        let config_path = dir.path().join("config.yaml");
        std::fs::write(&config_path, "existing content").unwrap();

        let args = init_args(dir.path());
        let err = args.run().unwrap_err();

        assert!(
            err.to_string().contains("already exists"),
            "expected 'already exists' error: {err}"
        );
    }

    #[test]
    fn fails_if_schema_exists() {
        let dir = tempfile::tempdir().unwrap();
        let schema_path = dir.path().join("config.schema.json");
        std::fs::write(&schema_path, "{}").unwrap();

        let args = init_args(dir.path());
        let err = args.run().unwrap_err();

        assert!(
            err.to_string().contains("already exists"),
            "expected 'already exists' error: {err}"
        );
    }

    #[test]
    fn force_overwrites_existing_files() {
        let dir = tempfile::tempdir().unwrap();
        let config_path = dir.path().join("config.yaml");
        let schema_path = dir.path().join("config.schema.json");

        std::fs::write(&config_path, "old config").unwrap();
        std::fs::write(&schema_path, "old schema").unwrap();

        let args = InitArgs {
            output: dir.path().to_path_buf(),
            config_name: "config.yaml".to_string(),
            schema_name: "config.schema.json".to_string(),
            force: true,
        };

        args.run().unwrap();

        let new_config = std::fs::read_to_string(&config_path).unwrap();
        let new_schema = std::fs::read_to_string(&schema_path).unwrap();

        assert_ne!(new_config, "old config", "config should be overwritten");
        assert_ne!(new_schema, "old schema", "schema should be overwritten");
    }

    #[test]
    fn custom_file_names() {
        let dir = tempfile::tempdir().unwrap();

        let args = InitArgs {
            output: dir.path().to_path_buf(),
            config_name: "my-config.yaml".to_string(),
            schema_name: "my-schema.json".to_string(),
            force: false,
        };

        args.run().unwrap();

        assert!(dir.path().join("my-config.yaml").exists());
        assert!(dir.path().join("my-schema.json").exists());
    }
}
