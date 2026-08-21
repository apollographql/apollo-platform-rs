use apollo_errors::Error;
use jsonschema::paths::Location;
use miette::Diagnostic;
use miette::SourceSpan;
use std::sync::Arc;

#[derive(Debug, Diagnostic, Error)]
#[diagnostic()]
pub(crate) enum ExpandErrorKind {
    #[error("environment variable not present")]
    #[diagnostic(code(apollo::configuration::env_missing))]
    NotPresent {
        #[label("environment variable not present")]
        span: SourceSpan,
    },
    #[error("invalid expansion kind")]
    #[diagnostic(code(apollo::configuration::env_invalid))]
    #[diagnostic(help("only `env.` expansions are supported"))]
    InvalidExpansion {
        #[label("invalid expansion kind")]
        span: SourceSpan,
    },
    #[error("expanded value contains invalid characters")]
    #[diagnostic(code(apollo::configuration::env_invalid))]
    #[diagnostic(help(
        "environment variables must contain UTF-8 values to be used in configuration"
    ))]
    NotUnicode {
        #[label("could not expand this value")]
        span: SourceSpan,
    },
    #[error("invalid bare expansion")]
    #[diagnostic(code(apollo::configuration::env_invalid))]
    UnprefixedExpansion {
        #[label("change this to `${{env.{name}}}`")]
        span: SourceSpan,
        name: String,
    },
}

#[derive(Debug, Diagnostic, Error)]
#[error("could not expand configuration values")]
#[diagnostic(code(apollo::configuration::expansion))]
pub struct ExpandError {
    // fields are pub(crate) so we can construct these
    // and inspect the fields in unit tests
    #[source_code]
    pub(crate) source_code: Arc<str>,
    #[related]
    pub(crate) errors: Vec<ExpandErrorKind>,
}

/// A JSON schema validation error.
#[derive(Debug, Error, Diagnostic)]
#[error("{message}")]
#[diagnostic(code(apollo::configuration::validation))]
pub struct ValidationError {
    /// Absent when the configuration did not come from YAML, so there is nothing to point at.
    #[label("{message}")]
    pub(crate) label: Option<SourceSpan>,
    pub(crate) message: String,
}

/// One rule that a configuration broke, phrased for the user whose configuration broke it.
#[derive(Debug)]
pub struct ValidationMessage {
    path: String,
    message: String,
    help: Option<String>,
}

impl ValidationMessage {
    /// The JSON pointer to the value that broke the rule, empty at the document root.
    pub fn path(&self) -> &str {
        &self.path
    }

    /// What the rule requires.
    pub fn message(&self) -> &str {
        &self.message
    }

    /// The rule's help text, where it carries one.
    pub fn help(&self) -> Option<&str> {
        self.help.as_deref()
    }
}

/// A reported diagnostic and the JSON pointer to the value it was reported at, empty at the
/// document root.
#[derive(Debug)]
pub(crate) struct Located {
    pub(crate) path: Location,
    pub(crate) diagnostic: Box<dyn Diagnostic + Send + Sync + 'static>,
}

/// A list of JSON schema validation errors.
#[derive(Debug, Error)]
#[error("schema validation error")]
#[diagnostic(code(apollo::configuration::schema))]
pub struct ValidationErrors {
    /// Absent when the configuration was not parsed from a document, so there is nothing for a
    /// reported failure to point into.
    pub(crate) source_code: Option<Arc<str>>,
    pub(crate) errors: Vec<Located>,
}

/// Kept in step with the `#[diagnostic(code(...))]` attribute above, which the `Error` derive
/// reads for the error catalog, by `the_reported_code_matches_the_catalog`.
const SCHEMA_ERROR_CODE: &str = "apollo::configuration::schema";

impl Diagnostic for ValidationErrors {
    fn code(&self) -> Option<Box<dyn std::fmt::Display + '_>> {
        Some(Box::new(SCHEMA_ERROR_CODE))
    }

    fn source_code(&self) -> Option<&dyn miette::SourceCode> {
        self.source_code
            .as_ref()
            .map(|source| source as &dyn miette::SourceCode)
    }

    /// The failures as they were reported, so a caller still recognises an error it raised itself.
    fn related<'a>(&'a self) -> Option<Box<dyn Iterator<Item = &'a dyn Diagnostic> + 'a>> {
        Some(Box::new(
            self.errors
                .iter()
                .map(|error| error.diagnostic.as_ref() as &dyn Diagnostic),
        ))
    }
}

impl ValidationErrors {
    /// One entry per rule the configuration broke.
    ///
    /// Read the failures this way when there is no YAML to render them against — a configuration
    /// built in code, or one a host parsed itself.
    ///
    /// # Example
    /// ```rust
    /// # use apollo_configuration::{configuration, ErrorCollector};
    /// # #[configuration(validate = validate_ports)]
    /// # struct Config {
    /// #     #[config(default = 80)]
    /// #     port: u16,
    /// # }
    /// # fn validate_ports(config: &Config, mut errors: ErrorCollector<'_>) {
    /// #     if config.port < 1024 {
    /// #         errors.report_simple("port must be 1024 or above");
    /// #     }
    /// # }
    /// let errors = apollo_configuration::validate(Config { port: 80 })
    ///     .expect_err("80 is below 1024");
    ///
    /// let reported: Vec<String> = errors
    ///     .messages()
    ///     .map(|failure| failure.message().to_owned())
    ///     .collect();
    /// assert_eq!(reported, ["port must be 1024 or above"]);
    /// ```
    pub fn messages(&self) -> impl Iterator<Item = ValidationMessage> + '_ {
        self.errors.iter().map(|error| ValidationMessage {
            path: error.path.as_str().to_owned(),
            message: error.diagnostic.to_string(),
            help: error.diagnostic.help().map(|help| help.to_string()),
        })
    }

    /// The failures as the rules reported them.
    ///
    /// Downcast an entry, as an [`Error`](std::error::Error), to act on a failure a rule of yours
    /// raised rather than only render it.
    ///
    /// # Example
    /// ```rust
    /// # use apollo_configuration::{configuration, ErrorCollector};
    /// # #[derive(Debug, apollo_errors::Error, miette::Diagnostic)]
    /// # #[error("ports below 1024 are reserved")]
    /// # #[diagnostic(code(example::reserved_port))]
    /// # struct Reserved {
    /// #     lowest_allowed: u16,
    /// # }
    /// # #[configuration(validate = validate_ports)]
    /// # struct Config {
    /// #     #[config(default = 80)]
    /// #     port: u16,
    /// # }
    /// # fn validate_ports(config: &Config, mut errors: ErrorCollector<'_>) {
    /// #     if config.port < 1024 {
    /// #         errors.report(Reserved { lowest_allowed: 1024 });
    /// #     }
    /// # }
    /// let errors = apollo_configuration::validate(Config { port: 80 })
    ///     .expect_err("80 is below 1024");
    ///
    /// let lowest: Vec<u16> = errors
    ///     .reported()
    ///     .filter_map(|failure| (failure as &dyn std::error::Error).downcast_ref::<Reserved>())
    ///     .map(|reserved| reserved.lowest_allowed)
    ///     .collect();
    /// assert_eq!(lowest, [1024]);
    /// ```
    pub fn reported(&self) -> impl Iterator<Item = &(dyn Diagnostic + Send + Sync + 'static)> {
        self.errors.iter().map(|error| error.diagnostic.as_ref())
    }
}

/// Errors that can occur when transforming the YAML input to a JSON-compatible value.
///
/// Not all values that YAML can represent are supported in apollo-configuration.
#[derive(Debug, Error, Diagnostic)]
pub enum YamlToJsonError {
    /// Error raised when NaN/Infinity are used in YAML values.
    ///
    /// NaN/Infinity are supported in YAML, but not in JSON schema. apollo-configuration rejects those
    /// values.
    #[error("unsupported value")]
    #[diagnostic(code(apollo::configuration::invalid_number))]
    InvalidNumberError {
        #[source_code]
        source_code: Arc<str>,
        #[label("NaN/Infinity are not suported in configuration")]
        label: SourceSpan,
    },

    /// Error raised when an object with non-string keys appears in a YAML value.
    ///
    /// YAML supports any type of key value in mappings, but JSON schema does not. apollo-configuration
    /// rejects such values.
    #[error("unsupported key")]
    #[diagnostic(code(apollo::configuration::invalid_mapping))]
    InvalidMappingError {
        #[source_code]
        source_code: Arc<str>,
        #[label("non-string mapping keys are not supported in configuration")]
        label: SourceSpan,
    },
}

/// Top-level error type.
#[derive(Debug, Error, Diagnostic)]
#[non_exhaustive]
pub enum ConfigError {
    #[error("{error}")]
    #[diagnostic(code(apollo::configuration::parse))]
    ParseError {
        #[from]
        error: serde_yaml::Error,
    },

    #[error("{error}")]
    #[diagnostic(code(apollo::configuration::parse))]
    // TODO: Split this between parse error and JsonConversionError?
    ParseError2 {
        #[from]
        error: saphyr::ScanError,
    },

    // XXX(@goto-bus-stop): I don't love the way this looks in CLI error reports. There is a
    // tension between providing useful enough context in the main message in text formats like
    // JSON, and putting information in the most relevant place in CLI diagnostics.
    #[error("failed to parse value: {error}")]
    #[diagnostic(code(apollo::configuration::parse))]
    InvalidValue {
        #[source_code]
        source_code: Arc<str>,
        #[label("this value could not be parsed")]
        label: Option<SourceSpan>,
        // XXX(@goto-bus-stop): this should really be annotated with `#[source]`, but then it
        // looks a bit crap in CLI error reports!
        error: serde_json::Error,
    },

    #[error(transparent)]
    #[diagnostic(transparent)]
    ValidationError(#[from] ValidationErrors),

    #[error(transparent)]
    #[diagnostic(transparent)]
    JsonConversionError(#[from] YamlToJsonError),

    #[error(transparent)]
    #[diagnostic(transparent)]
    ExpansionError(#[from] ExpandError),
}

#[cfg(test)]
mod tests {
    use super::SCHEMA_ERROR_CODE;

    /// The code is written out twice: as the attribute the `Error` derive registers in the error
    /// catalog, and as the one `ValidationErrors` renders with.
    #[test]
    fn the_reported_code_matches_the_catalog() {
        let registered = apollo_errors::error_catalog()
            .iter()
            .filter(|entry| entry.type_name == "ValidationErrors")
            .flat_map(|entry| entry.variants.iter())
            .map(|variant| variant.code.default)
            .collect::<Vec<_>>();

        assert_eq!(registered, [SCHEMA_ERROR_CODE]);
    }
}
