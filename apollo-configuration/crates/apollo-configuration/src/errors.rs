use apollo_errors::Error;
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
    /// A reference inside an injected value named something that is not set.
    ///
    /// Separate from [`Self::NotPresent`] because there is no document location to label: the
    /// line the document has at that path is the one the injection overrode, and pointing at it
    /// would blame the operator for a value they did not write. The code matches its
    /// document-sourced counterpart, so a consumer matching on codes sees the same failure
    /// whichever way the value arrived.
    #[error("{detail}")]
    #[diagnostic(code(apollo::configuration::env_missing))]
    InjectedNotPresent {
        detail: String,
        #[help]
        provenance: String,
    },
    /// An expansion inside an injected value was malformed or unusable, with no document location
    /// to label for the same reason as [`Self::InjectedNotPresent`].
    #[error("{detail}")]
    #[diagnostic(code(apollo::configuration::env_invalid))]
    InjectedInvalid {
        detail: String,
        #[help]
        provenance: String,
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
    #[label("{message}")]
    pub(crate) label: SourceSpan,
    pub(crate) message: String,
}

/// A list of JSON schema validation errors.
#[derive(Debug, Error, Diagnostic)]
#[error("schema validation error")]
#[diagnostic(code(apollo::configuration::schema))]
pub struct ValidationErrors {
    #[source_code]
    pub(crate) source_code: Arc<str>,
    #[related]
    pub(crate) errors: Vec<Box<dyn Diagnostic + Send + Sync + 'static>>,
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

    /// See [`InjectedValueError`].
    #[error(transparent)]
    #[diagnostic(transparent)]
    InjectedValue(InjectedValueError),

    /// One or more values passed to
    /// [`ParseYamlOptions::inject`](crate::ParseYamlOptions::inject) could not be written. Each
    /// one's path conflicted with a non-object value already there, either the document's own
    /// structure or an earlier injection in the same call.
    #[error("one or more overrides could not be applied")]
    #[diagnostic(code(apollo::configuration::injection_refused))]
    InjectionRefused {
        #[related]
        errors: Vec<InjectionRefusedError>,
    },

    #[error(transparent)]
    #[diagnostic(transparent)]
    JsonConversionError(#[from] YamlToJsonError),

    #[error(transparent)]
    #[diagnostic(transparent)]
    ExpansionError(#[from] ExpandError),

    #[error(transparent)]
    #[diagnostic(transparent)]
    InvalidSchema(InvalidSchemaError),
}

/// A value that did not come from the document as written -- injected by
/// [`ParseYamlOptions::inject`](crate::ParseYamlOptions::inject), or written by
/// [`ParseYamlOptions::transform`](crate::ParseYamlOptions::transform) -- could not be
/// deserialized into the type the field declares.
///
/// Covers deserialization alone. A JSON-schema mismatch or a `#[config(validate = fn)]` check
/// against such a value reports through the validation path, which attributes the source on the
/// diagnostic it already built.
///
/// There is no span to label: the value never appeared at this path in the document, so the
/// provenance is all there is to point at.
#[derive(Debug, Error, Diagnostic)]
#[error("{message}")]
#[diagnostic(code(apollo::configuration::injected_value))]
pub struct InjectedValueError {
    pub(crate) message: String,
    #[help]
    pub(crate) provenance: String,
}

/// A caller's own diagnostic, reported through
/// [`ErrorCollector::report`](crate::ErrorCollector::report) against a value that was injected
/// rather than read from the document.
///
/// The caller's diagnostic is kept whole -- its message, its code, anything it labels -- with the
/// source of the value attached, so an error on an injected value names the environment variable
/// or flag behind it however the caller chose to report it.
#[derive(Debug)]
pub(crate) struct InjectedDiagnostic {
    pub(crate) inner: Box<dyn Diagnostic + Send + Sync + 'static>,
    pub(crate) provenance: String,
}

impl std::fmt::Display for InjectedDiagnostic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.inner.fmt(f)
    }
}

impl std::error::Error for InjectedDiagnostic {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.inner.source()
    }
}

// Hand-written rather than derived: a derived `Diagnostic` carries its own `code`, and that code
// replaces the caller's. Forwarding every accessor keeps the diagnostic the caller built --
// its code, its labels, its severity -- and adds the provenance as the one thing this wrapper
// contributes.
impl Diagnostic for InjectedDiagnostic {
    fn code(&self) -> Option<Box<dyn std::fmt::Display + '_>> {
        self.inner.code()
    }

    fn severity(&self) -> Option<miette::Severity> {
        self.inner.severity()
    }

    fn url(&self) -> Option<Box<dyn std::fmt::Display + '_>> {
        self.inner.url()
    }

    fn labels(&self) -> Option<Box<dyn Iterator<Item = miette::LabeledSpan> + '_>> {
        self.inner.labels()
    }

    fn source_code(&self) -> Option<&dyn miette::SourceCode> {
        self.inner.source_code()
    }

    fn related(&self) -> Option<Box<dyn Iterator<Item = &dyn Diagnostic> + '_>> {
        self.inner.related()
    }

    fn help(&self) -> Option<Box<dyn std::fmt::Display + '_>> {
        Some(Box::new(&self.provenance))
    }
}

/// An override could not be written because its path conflicts with a non-object value already
/// there — the document's own structure, or an earlier injection in the same call.
#[derive(Debug, Error, Diagnostic)]
#[error("{message}")]
#[diagnostic(code(apollo::configuration::injection_refused))]
pub struct InjectionRefusedError {
    pub(crate) message: String,
}

/// A schema could not be used to validate a document. Either a schema supplied to
/// [`ParseYamlOptions::schema`](crate::ParseYamlOptions::schema) failed the JSON Schema
/// meta-schema check, or no validator could be built from the schema under the draft in force.
#[derive(Debug, Error, Diagnostic)]
#[error("{message}")]
#[diagnostic(code(apollo::configuration::invalid_schema))]
pub struct InvalidSchemaError {
    pub(crate) message: String,
}
