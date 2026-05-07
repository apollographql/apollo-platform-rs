//! Error catalog introspection commands.
//!
//! The `errors catalog` command exports all registered error types. This is useful for:
//! - Documenting error codes for API consumers
//! - Generating client-side error handling code
//! - Auditing error definitions across the application

use apollo_errors::error_catalog;
use clap::{Subcommand, ValueEnum};
use miette::Result;

#[derive(Subcommand)]
pub(crate) enum ErrorsCommand {
    /// Print the error catalog
    Catalog {
        /// Output format
        #[arg(short = 'o', long = "output", default_value = "text")]
        format: OutputFormat,
    },
}

#[derive(Clone, Copy, Default, ValueEnum)]
pub(crate) enum OutputFormat {
    /// Human-readable text format
    #[default]
    Text,
    /// JSON format
    Json,
    /// YAML format
    Yaml,
}

impl ErrorsCommand {
    pub fn run(self) -> Result<()> {
        match self {
            Self::Catalog { format } => {
                let catalog = error_catalog(); // @readme:error-catalog

                match format {
                    OutputFormat::Json => {
                        println!("{}", serde_json::to_string_pretty(&catalog).unwrap());
                    }
                    OutputFormat::Yaml => {
                        println!("{}", serde_yml::to_string(&catalog).unwrap());
                    }
                    OutputFormat::Text => {
                        for error in &catalog {
                            println!("{}", error.type_name);
                            println!("{}", "=".repeat(error.type_name.len()));
                            println!();

                            for variant in &error.variants {
                                println!("  {} ({})", variant.name, variant.code.default);
                                println!("    Message: {}", variant.message);
                                println!("    HTTP Status: {}", variant.http_status);

                                if let Some(help) = variant.help {
                                    println!("    Help: {}", help);
                                }
                                if let Some(url) = variant.url {
                                    println!("    URL: {}", url);
                                }
                                if let Some(severity) = variant.severity {
                                    println!("    Severity: {}", severity);
                                }
                                if !variant.fields.is_empty() {
                                    println!("    Fields:");
                                    for field in variant.fields {
                                        let kind = if field.is_extension {
                                            "extension"
                                        } else {
                                            "internal"
                                        };
                                        // Clean up type string (macro generates "std :: io :: Error")
                                        let ty = field.ty.replace(" :: ", "::");
                                        println!(
                                            "      - {}: {} ({})",
                                            field.output_name, ty, kind
                                        );
                                    }
                                }
                                println!();
                            }
                        }

                        if catalog.is_empty() {
                            println!("No errors registered.");
                        }
                    }
                }

                Ok(())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_format_default() {
        let format = OutputFormat::default();
        assert!(matches!(format, OutputFormat::Text));
    }

    #[test]
    fn catalog_json_format_succeeds() {
        let cmd = ErrorsCommand::Catalog {
            format: OutputFormat::Json,
        };
        assert!(cmd.run().is_ok());
    }

    #[test]
    fn catalog_yaml_format_succeeds() {
        let cmd = ErrorsCommand::Catalog {
            format: OutputFormat::Yaml,
        };
        assert!(cmd.run().is_ok());
    }

    #[test]
    fn catalog_text_format_succeeds() {
        let cmd = ErrorsCommand::Catalog {
            format: OutputFormat::Text,
        };
        assert!(cmd.run().is_ok());
    }
}
