use apollo_errors::Error;
use miette::Diagnostic;
use miette::SourceSpan;
use std::sync::Arc;

use crate::YamlLocationData;
use crate::secrets::Redaction;

#[derive(Debug, Diagnostic, Error)]
#[diagnostic()]
pub(crate) enum ExpandErrorKind {
    #[error("expansion value not present")]
    #[diagnostic(code(apollo::configuration::expansion_missing))]
    NotPresent {
        #[label("expansion value not present")]
        span: SourceSpan,
        // Injected values have no YAML label showing the missing variable name.
        name: String,
    },
    #[error("invalid expansion kind")]
    #[diagnostic(code(apollo::configuration::expansion_invalid))]
    #[diagnostic(help("no configured provider recognizes this expansion kind"))]
    InvalidExpansion {
        #[label("invalid expansion kind")]
        span: SourceSpan,
    },
    #[error("expanded value contains invalid characters")]
    #[diagnostic(code(apollo::configuration::expansion_invalid))]
    #[diagnostic(help("expanded values must be valid UTF-8"))]
    NotUnicode {
        #[label("could not expand this value")]
        span: SourceSpan,
    },
    #[error("could not resolve expansion")]
    #[diagnostic(code(apollo::configuration::expansion_unreadable))]
    #[diagnostic(help("{message}"))]
    Unreadable {
        #[label("could not resolve this value")]
        span: SourceSpan,
        message: String,
    },
    #[error("invalid bare expansion")]
    #[diagnostic(code(apollo::configuration::expansion_invalid))]
    #[diagnostic(help("use `${{kind.NAME}}` with a configured provider"))]
    UnprefixedExpansion {
        #[label("include a configured kind prefix")]
        span: SourceSpan,
    },
    // Expanded values may contain secrets; report only the expected type.
    #[error("expanded value is not {declared}")]
    #[diagnostic(code(apollo::configuration::expansion_not_a_number))]
    #[diagnostic(help("the schema declares this field as {declared}"))]
    NotANumber {
        #[label("this value does not parse as {declared}")]
        span: SourceSpan,
        /// The declared type, with its article: `an integer` or `a number`.
        declared: &'static str,
    },
    #[error("expanded value is not a boolean")]
    #[diagnostic(code(apollo::configuration::expansion_not_a_boolean))]
    #[diagnostic(help("the schema declares this field as a boolean; use `true` or `false`"))]
    NotABoolean {
        #[label("this value does not parse as a boolean")]
        span: SourceSpan,
    },
    #[error("{detail}")]
    #[diagnostic(code(apollo::configuration::expansion_missing))]
    InjectedNotPresent {
        detail: String,
        #[help]
        provenance: String,
    },
    #[error("{detail}")]
    #[diagnostic(code(apollo::configuration::expansion_invalid))]
    InjectedInvalid {
        detail: String,
        #[help]
        provenance: String,
    },
    /// A reference inside an injected value named something that could not be read, with no
    /// document location to label for the same reason as [`Self::InjectedNotPresent`].
    #[error("{detail}")]
    #[diagnostic(code(apollo::configuration::expansion_unreadable))]
    InjectedUnreadable {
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

/// A document that could not be read as YAML.
///
/// The label marks where reading stopped, when the error has a known position.
///
/// Most errors found while reading values carry a copy of the document with its secrets hidden,
/// so the diagnostic shows a snippet. These errors carry no source:
///
/// - most YAML syntax errors;
/// - a mapping that repeats a key;
/// - a file with more than one document.
///
/// The label of an error without a source is a byte offset into the original document.
///
/// If the value an error could not read is secret, its message is withheld and gives only the
/// position. In a file that repeats a key or has more than one document, which value is secret is
/// unknown, so the message is withheld whenever the configuration has any secret field. It gives
/// the position when the error has one, and says when a key is repeated without naming the key.
#[derive(Debug, Error, Diagnostic)]
#[error("{message}")]
#[diagnostic(code(apollo::configuration::parse))]
pub struct YamlReadError {
    message: String,
    #[source_code]
    source_code: Option<Arc<str>>,
    #[label]
    span: Option<SourceSpan>,
}

impl YamlReadError {
    /// `yaml_serde` counts its locations in bytes. Like its own messages, this treats a location
    /// at the first line and column as unknown: errors it cannot place are reported there.
    ///
    /// With a `redaction`, the error carries its copy of the document and the label moves onto it.
    ///
    /// `yaml_serde` quotes the value it could not read, as in `invalid value: string "hunter2",
    /// expected an integer` for `!!int hunter2`, or the key of a duplicate entry. When that node
    /// is secret, the message is replaced with one that only gives the position, and says a key is
    /// repeated when that is the error. Without a `redaction` no node can be placed, so the
    /// message is replaced whenever `marks_secrets`.
    pub(crate) fn from_yaml_serde(
        error: yaml_serde::Error,
        text: &str,
        location_data: &YamlLocationData,
        redaction: Option<&Redaction>,
        marks_secrets: bool,
    ) -> Self {
        let location = error.location();
        let withheld = match redaction {
            Some(redaction) => location
                .as_ref()
                .is_some_and(|location| reads_secret(location_data, redaction, location.index())),
            None => marks_secrets,
        };
        let location = location.filter(|location| location.line() > 1 || location.column() > 1);
        let message = if withheld {
            let message = error.to_string();
            let (what, withheld) = if is_repeated_key(&message) {
                ("a key is repeated", "key withheld")
            } else {
                ("failed to read value", "message withheld")
            };
            let position = location.as_ref().map_or_else(String::new, |location| {
                format!(" at line {} column {}", location.line(), location.column())
            });
            format!(
                "{what}{position} ({withheld}: {})",
                withheld_reason(redaction)
            )
        } else {
            error.to_string()
        };
        let span =
            location.map(|location| SourceSpan::new(location.index().min(text.len()).into(), 0));
        match redaction {
            Some(redaction) => Self {
                message,
                source_code: Some(redaction.source_code()),
                span: redaction.map_span_option(span),
            },
            None => Self {
                message,
                source_code: None,
                span,
            },
        }
    }

    /// `offset` is the byte offset of the error's marker, which `saphyr` counts in characters.
    pub(crate) fn from_saphyr(error: saphyr::ScanError, offset: usize) -> Self {
        Self {
            message: error.to_string(),
            source_code: None,
            span: Some(SourceSpan::new(offset.into(), 0)),
        }
    }
}

/// Why a `yaml_serde` message was replaced.
fn withheld_reason(redaction: Option<&Redaction>) -> &'static str {
    match redaction {
        Some(_) => "the value is secret",
        None => "the document may hold secret values",
    }
}

/// Whether a `yaml_serde` message reports a mapping that repeats a key.
///
/// The message is `duplicate entry ...`, after the path to the mapping when it is nested. A
/// message that quotes a value has a `"` before it, so a match after one is inside a quoted value.
fn is_repeated_key(message: &str) -> bool {
    message.starts_with("duplicate entry ")
        || message
            .split_once(": duplicate entry ")
            .is_some_and(|(path, _)| !path.contains('"'))
}

/// Whether the node `yaml_serde` was reading at byte `offset` is secret.
///
/// `yaml_serde` places the error at the start of the node's tag or anchor, which the node's own
/// span leaves out, so this checks the first node that starts at or after `offset`. Only that
/// node's start is compared: its span runs on over the whitespace after it, which a secret's
/// recorded span does not.
fn reads_secret(location_data: &YamlLocationData, redaction: &Redaction, offset: usize) -> bool {
    location_data
        .first_node_from(offset)
        .is_some_and(|span| redaction.is_secret(SourceSpan::new(span.offset().into(), 0)))
}

/// Top-level error type.
#[derive(Debug, Error, Diagnostic)]
#[non_exhaustive]
pub enum ConfigError {
    #[error(transparent)]
    #[diagnostic(transparent)]
    ParseError(#[from] YamlReadError),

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

    /// One or more overrides were rejected. See
    /// [`ConfigParserBuilder::inject`](crate::ConfigParserBuilder::inject) for accepted paths.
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

/// An invalid injected value. The diagnostic's help names its environment variable or CLI flag.
#[derive(Debug, Error, Diagnostic)]
#[error("{message}")]
#[diagnostic(code(apollo::configuration::injected_value))]
pub struct InjectedValueError {
    pub(crate) message: String,
    #[help]
    pub(crate) provenance: String,
}

/// A diagnostic with injection sources added to its help text.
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

    fn diagnostic_source(&self) -> Option<&dyn Diagnostic> {
        self.inner.diagnostic_source()
    }

    fn help(&self) -> Option<Box<dyn std::fmt::Display + '_>> {
        match self.inner.help() {
            Some(inner) => Some(Box::new(format!("{inner}\n{}", self.provenance))),
            None => Some(Box::new(&self.provenance)),
        }
    }
}

/// A rejected override in [`ConfigError::InjectionRefused`]. Its message names the source
/// and explains why the override could not be applied.
#[derive(Debug, Error, Diagnostic)]
#[error("{message}")]
#[diagnostic(code(apollo::configuration::injection_refused))]
pub struct InjectionRefusedError {
    pub(crate) message: String,
}

/// Why the schema is unusable: it is invalid under the selected draft, or it carries a reference
/// that does not resolve.
#[derive(Debug, Error, Diagnostic)]
#[error("{message}")]
#[diagnostic(code(apollo::configuration::invalid_schema))]
pub struct InvalidSchemaError {
    pub(crate) message: String,
}
