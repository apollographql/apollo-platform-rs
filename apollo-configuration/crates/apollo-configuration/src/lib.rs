//! A typed, friendly configuration system for Apollo products.
//!
//! # The `#[configuration]` attribute
//!
//! apollo-configuration's `#[configuration]` attribute provides:
//! - Parsing of YAML files with friendly error reporting
//! - JSON schema generation
//! - Validation of user input according to that JSON schema
//! - Defaulting of field values
//! - Expansion of environment variables
//!
//! ```rust
//! use apollo_configuration::configuration;
//! use apollo_configuration::parse_yaml;
//!
//! #[configuration]
//! struct CsrfConfig {
//!     #[config(default = true)]
//!     enabled: bool,
//!     #[config(default = default_required_headers())]
//!     required_headers: Vec<String>,
//! }
//!
//! fn default_required_headers() -> Vec<String> {
//!     vec![
//!         "x-apollo-operation-name".to_string(),
//!         "apollo-require-preflight".to_string(),
//!     ]
//! }
//! ```
//!
//! ## JSON Schema Generation
//! Use [`export_json_schema`] to generate a JSON schema for a [`Configuration`] struct.
//!
//! ## YAML Parsing
//! Use [`parse_yaml`] to parse and validate YAML text into a [`Configuration`] struct.
//!
//! ## Validation
//! Configuration structs are validated using JSON Schema, and each field is validated according to
//! its own [validation rules](#field-validation). It's common for configuration structures to
//! require "cross-cutting" validation: for example, disallowing two features that cannot be used
//! together. To do things like this, you can add an additional custom validation function using
//! the `#[configuration(validate)]` attribute.
//!
//! ```rust
//! use apollo_configuration::configuration;
//! use apollo_configuration::ErrorCollector;
//!
//! #[configuration]
//! struct HomepageConfig {
//!     enabled: bool,
//!     graph_ref: Option<String>,
//! }
//!
//! #[configuration]
//! struct ApolloSandboxConfig {
//!     enabled: bool,
//! }
//!
//! #[configuration(validate = validate_config)]
//! struct Config {
//!     homepage: HomepageConfig,
//!     sandbox: ApolloSandboxConfig,
//! }
//!
//! fn validate_config(config: &Config, mut errors: ErrorCollector<'_>) {
//!     if config.homepage.enabled && config.sandbox.enabled {
//!         errors.nest("sandbox")
//!             .report_simple("sandbox can only be enabled if homepage is disabled");
//!     }
//! }
//! ```
//!
//! # The `#[config]` attribute
//! The `#[config]` attribute can be used on the structure's fields to change how fields are
//! parsed, validated, and displayed.
//!
//! ## Optional/Required fields
//! All fields are assumed to be optional by default. The type's [`Default`] impl is used when a
//! field is absent during deserialization. If a field is required, mark it with
//! `#[config(required)]`. If a configuration structure contains any required fields, it will not
//! implement [`Default`].
//!
//! If a field's type does not have a [`Default`] impl, you can provide a default value:
//! ```rust
//! # use std::num::NonZeroUsize;
//! # use apollo_configuration::configuration;
//! #
//! #[configuration]
//! struct CacheConfig {
//!     #[config(default = NonZeroUsize::new(500).unwrap())]
//!     cache_size: NonZeroUsize,
//! }
//! ```
//!
//! ## Field validation
//! apollo-configuration supports schema-level validation and fully custom validation.
//!
//! Schema-level validation works by using one of the below sub-attributes inside the `#[config]`
//! attribute:
//!
//! - `range(min = 0, max = 1024)` - Restrict the value of an integer field to the given range.
//! - `length(min = 0, max = 256)` - Restrict the length of a string or array field to the given
//!   range.
//! - `length(exact = 10)` - Require a string or array field to have the given length exactly.
//! - `pattern(r"^\d+$")` - Require a string field to match the given regular expression.
//!
//! Schema-level validation is also reflected in the generated JSON schema.
//!
//! Custom validation works by specifying a validation function in the `#[config(validate)]`
//! attribute:
//!
//! ```rust
//! use apollo_configuration::configuration;
//! use apollo_configuration::ErrorCollector;
//!
//! #[configuration]
//! struct Config {
//!     #[config(validate = validate_div_by_3)]
//!     magic_number: usize,
//! }
//!
//! fn validate_div_by_3(magic_number: &usize, mut errors: ErrorCollector<'_>) {
//!     if !magic_number.is_multiple_of(3) {
//!         errors.report_simple("magic number must be divisible by 3");
//!     }
//! }
//! ```
//!
//! Custom validation is not reflected in the JSON schema. Generally, schema-level validation
//! should be preferred. However, custom validation supports rich diagnostics using
//! [`ErrorCollector::report`], so it can still be a good choice if schema-level validation gives poor
//! errors.
//!
//! Custom validation can be disabled using the `#[config(skip_validate)]` attribute. This
//! can be necessary when using external types that do not implement `Validate`:
//!
//! ```rust
//! use apollo_configuration::configuration;
//!
//! #[configuration]
//! struct Config {
//!     #[config(skip_validate, default = tinystr::TinyAsciiStr::try_from_utf8(b"unnamed").unwrap())]
//!     #[schemars(with = "String")]
//!     name: tinystr::TinyAsciiStr<16>,
//! }
//! ```
//!
//! # Expansion
//!
//! Your users can write `${env.VAR_NAME}` syntax inside YAML values to insert the value of an
//! environment variable into the configuration. This can be used to include more dynamic values
//! or secrets without having to write them into the configuration file.
//!
//! It is an error to reference an environment variable that is not defined. The bash-style
//! defaulting syntax can be used to handle optional environment variables:
//! `${env.VAR_NAME:-default}`.
//!
//! If your configuration structure contains secrets, API keys, passwords, or sensitive URLs,
//! remember to use a redaction helper such as [`apollo-redaction`].
//!
//! [`apollo-redaction`]: https://docs.rs/apollo-redaction
//!
//! # Values from outside the document
//!
//! Use [`ParseYamlOptions::inject`] to supply configuration values from environment variables
//! or command-line flags. See [`provenance`] for an example.
//!
//! # Types for use as configuration values
//!
//! Primitive Rust types and several ecosystem types are supported as configuration values.
//! The [`types`] module provides wrappers for common external types that can be
//! used in configuration.
//!
//! Available newtypes:
//! - [`types::Duration`] - human-readable format (`30s`, `5m`, `1h30m`, `100ms`)
//! - [`types::IpAddr`], [`types::Ipv4Addr`], [`types::Ipv6Addr`]
//! - [`types::SocketAddr`], [`types::SocketAddrV4`], [`types::SocketAddrV6`]
//! - [`types::Url`]
//! - [`types::Method`], [`types::Uri`], [`types::HeaderName`], [`types::HeaderValue`]
//! - [`types::MetadataKey`], [`types::MetadataValue`] - gRPC metadata types
//! - [`types::Regex`]
//!
//! To enable these types add the appropriate feature to the apollo-configuration dependency:
//! `duration`, `grpc`, `http`, `regex`, `url`
//!
//! All newtypes support wrapping with [`apollo_redaction::Redacted`] for sensitive values
//! like API keys or passwords:
//!
//! ```rust
//! use apollo_configuration::configuration;
//! use apollo_redaction::Redacted;
//!
//! #[configuration]
//! struct ApiConfig {
//!     #[config(required)]
//!     api_key: Redacted<String>,
//! }
//!
//! let config: ApiConfig = apollo_configuration::parse_yaml(
//!     "api_key: secret-key-123",
//!     &Default::default(),
//! ).unwrap();
//!
//! // The value is accessible but protected from accidental logging
//! assert_eq!(config.api_key.unredact(), "secret-key-123");
//! assert_eq!(config.api_key.to_string(), "[REDACTED]");
//! ```
//!
//! See the [`apollo-redaction`] crate for details.
//!
//! ## Limitation: secrets written as YAML anchors
//!
//! A secret's value is kept out of error messages and out of the document snippet printed
//! around them. That protection is keyed on *where the value sits in the document*, so it does
//! not follow a YAML alias back to its anchor:
//!
//! ```yaml
//! defaults: &pw hunter2   # <- printed as written
//! redis:
//!   password: *pw         # <- printed as `[REDACTED]`
//! ```
//!
//! The field itself is redacted, but the anchor that supplies its value is at an ordinary,
//! non-secret path, and any error reported near that line prints it in full. Write secrets
//! directly at the field that consumes them, or supply them through `${env.VAR}`, which is
//! never resolved in the document at all.
//!
//! ## Other types
//!
//! To use a type as a configuration value, it must implement these traits:
//! - [`Debug`]
//! - [`schemars::JsonSchema`]
//! - [`serde::Deserialize`]
//!
//! Where it makes sense, types used in configuration values should also implement [`Clone`],
//! [`Default`], and [`serde::Serialize`].
//!
//! # Enum configuration
//!
//! Enums can use the `#[configuration]` attribute. This is useful for configuration options
//! where the user selects between different modes or backends.
//!
//! ```rust
//! use apollo_configuration::configuration;
//!
//! #[configuration]
//! enum Endpoint {
//!     Http { url: String, timeout: u64 },
//!     Grpc { host: String, port: u16 },
//! }
//! ```
//!
//! ## Default variant
//!
//! Mark a variant with `#[config(default)]` to make the enum implement [`Default`]. When parsing
//! from YAML, omitted enum fields will use this default:
//!
//! ```rust
//! use apollo_configuration::configuration;
//! use apollo_configuration::parse_yaml;
//!
//! #[configuration]
//! #[derive(PartialEq, Eq)]
//! enum LogLevel {
//!     Debug,
//!     #[config(default)]
//!     Info,
//!     Warn,
//!     Error,
//! }
//!
//! #[configuration]
//! #[derive(PartialEq, Eq)]
//! struct Config {
//!     log_level: LogLevel,
//! }
//!
//! let config: Config = parse_yaml(r#"log_level: debug"#, &Default::default()).unwrap();
//! assert_eq!(config.log_level, LogLevel::Debug);
//!
//! let config: Config = parse_yaml(r#"{}"#, &Default::default()).unwrap();
//! assert_eq!(config.log_level, LogLevel::Info);
//! ```
//!
//! ## Unit variant fields
//!
//! Unit variant enums can be parsed directly from string values in YAML. The `#[configuration]`
//! attribute applies `#[serde(rename_all = "snake_case")]` automatically:
//!
//! ```rust
//! use apollo_configuration::configuration;
//!
//! #[configuration]
//! #[derive(PartialEq, Eq)]
//! enum EnabledMode {
//!     Measure,
//!     #[config(default)]
//!     Enforce,
//! }
//!
//! #[configuration]
//! struct DemandControlConfig {
//!     enabled: bool,
//!     mode: EnabledMode,
//! }
//!
//! let config: DemandControlConfig = apollo_configuration::parse_yaml(r#"
//!     enabled: true
//!     mode: measure
//! "#, &Default::default()).unwrap();
//! assert_eq!(config.mode, EnabledMode::Measure);
//! ```
//!
//! ## Struct variant fields
//!
//! Struct variant fields support the same `#[config(...)]` attributes as struct fields:
//!
//! ```rust
//! use apollo_configuration::configuration;
//!
//! #[configuration]
//! enum Endpoint {
//!     #[config(default)]
//!     Http {
//!         #[config(default = "http://localhost".to_string())]
//!         url: String,
//!         #[config(default = 30)]
//!         timeout: u64,
//!     },
//!     Grpc {
//!         #[config(required)]
//!         host: String,
//!         #[config(default = 9090)]
//!         port: u16,
//!     },
//! }
//! ```
//!
//! ## Tuple variant fields
//!
//! Tuple variants wrap a single inner type. The `#[config(...)]` attributes apply to the inner
//! type:
//!
//! ```rust
//! use apollo_configuration::configuration;
//!
//! #[configuration]
//! struct HttpConfig {
//!     #[config(default = "http://localhost".to_string())]
//!     url: String,
//! }
//!
//! #[configuration]
//! enum Endpoint {
//!     #[config(default)]
//!     Http(HttpConfig),
//!     Custom(String),
//! }
//! ```
//!
use std::sync::Arc;

use jsonschema::error::ValidationErrorKind;
use jsonschema::paths::LazyLocation;
use jsonschema::paths::Location;
use miette::Diagnostic;
use miette::SourceSpan;
use saphyr::LoadableYamlNode as _;
use saphyr::MarkedYamlOwned;
use schemars::JsonSchema;
use schemars::SchemaGenerator;
use serde::Deserialize;

mod errors;
pub mod expansion;
mod overridable;
#[doc(hidden)]
pub mod private;
pub mod provenance;
mod secrets;
pub mod types;
mod validate;

use secrets::Redaction;
use secrets::is_secret_schema_path;

pub use apollo_configuration_macros::configuration;
pub use errors::*;
pub use overridable::Overridable;
pub use validate::ErrorCollector;
pub use validate::Validate;
pub use validate::validate;

/// Marker trait for configuration structs. See the [`#[configuration]`][configuration] proc macro for
/// documentation.
pub trait Configuration: JsonSchema + for<'de> Deserialize<'de> + Validate {}

impl<T> Configuration for Box<T> where T: Configuration {}
// XXX(@goto-bus-stop): make sure we can do this?
// impl <T> Configuration for Arc<T> where T: Configuration {}

/// Return a JSON schema for the given configuration structure.
///
/// # Panics
/// Panics if the generated schema does not match the meta-schema.
/// This can happen only if [`schemars::JsonSchema`] was implemented incorrectly for a type.
pub fn export_json_schema<T: Configuration>() -> serde_json::Value {
    let schema = SchemaGenerator::default().root_schema_for::<T>().to_value();

    jsonschema::meta::validate(&schema).expect("generated schema is invalid");

    schema
}

fn empty_span() -> SourceSpan {
    SourceSpan::new(0.into(), 0)
}

// We have to do multiple things with our YAML values.
// 1. Validate according to JSON Schema: this requires a dynamic `serde_json::Value`.
// 2. Report errors with source location. This requires a parse tree with location data
// 2. Parse into a Rust struct with source locations. This requires serde + a parse tree with
//    location data
fn yaml_to_json<'a, 'b>(
    location_data: &YamlLocationData,
    location: LazyLocation<'a, 'b>,
    yaml: serde_yaml::Value,
) -> Result<serde_json::Value, YamlToJsonError> {
    let source_code = location_data.source_code.clone();
    let make_span = || {
        location_data
            .resolve_instance_span(&(&location).into())
            .unwrap_or_else(empty_span)
    };

    Ok(match yaml {
        serde_yaml::Value::Null => serde_json::Value::Null,
        serde_yaml::Value::Bool(value) => serde_json::Value::Bool(value),
        serde_yaml::Value::Number(value) => {
            serde_json::Value::Number(if let Some(inner) = value.as_i64() {
                inner.into()
            } else if let Some(inner) = value.as_f64() {
                serde_json::Number::from_f64(inner).ok_or_else(|| {
                    YamlToJsonError::InvalidNumberError {
                        source_code: source_code.clone(),
                        label: make_span(),
                    }
                })?
            } else {
                return Err(YamlToJsonError::InvalidNumberError {
                    source_code: source_code.clone(),
                    label: make_span(),
                });
            })
        }
        serde_yaml::Value::String(value) => serde_json::Value::String(value),
        serde_yaml::Value::Tagged(tagged) => yaml_to_json(location_data, location, tagged.value)?,
        serde_yaml::Value::Mapping(value) => serde_json::Value::Object(
            value
                .into_iter()
                .map(|(key, value)| {
                    let key = key
                        .as_str()
                        .ok_or_else(|| YamlToJsonError::InvalidMappingError {
                            source_code: source_code.clone(),
                            label: make_span(),
                        })?;
                    Ok::<_, YamlToJsonError>((
                        key.to_string(),
                        yaml_to_json(location_data, location.push(key), value)?,
                    ))
                })
                .collect::<Result<_, _>>()?,
        ),
        serde_yaml::Value::Sequence(value) => serde_json::Value::Array(
            value
                .into_iter()
                .enumerate()
                .map(|(index, value)| yaml_to_json(location_data, location.push(index), value))
                .collect::<Result<_, _>>()?,
        ),
    })
}

#[derive(Debug, PartialEq)]
struct YamlLocationData {
    source_code: Arc<str>,
    marked_yaml: MarkedYamlOwned,
    /// The byte offset of each character, for a document that is not all ASCII.
    ///
    /// `saphyr` counts its markers in characters, not bytes -- its `Marker::index` docstring says
    /// "in bytes" but the field it returns is declared "The index (in chars)", and the scanner
    /// advances it once per `char`. Every offset this crate uses is a byte offset, so the two have
    /// to be reconciled somewhere. For an all-ASCII document the two are equal and this stays
    /// `None`, which is the common case and costs nothing.
    char_offsets: Option<Vec<usize>>,
}

impl YamlLocationData {
    fn parse(text: &str) -> Result<Self, errors::ConfigError> {
        let source_code: Arc<str> = Arc::from(text);
        let mut loaded = MarkedYamlOwned::load_from_str(&source_code)?;
        let char_offsets = (!source_code.is_ascii()).then(|| {
            source_code
                .char_indices()
                .map(|(offset, _)| offset)
                .collect()
        });

        match loaded.len() {
            0 => Ok(Self::empty()),
            _ => Ok(Self {
                source_code,
                marked_yaml: loaded.remove(0),
                char_offsets,
            }),
        }
    }

    fn empty() -> Self {
        Self {
            source_code: Arc::from(""),
            marked_yaml: MarkedYamlOwned::from_bare_yaml(saphyr::Yaml::BadValue),
            char_offsets: None,
        }
    }

    /// Convert one of `saphyr`'s character-counted markers to a byte offset into
    /// [`Self::source_code`]. An index past the end of the document maps to its end, so a span
    /// reported beyond the source cannot produce an out-of-bounds slice.
    fn byte_offset(&self, char_index: usize) -> usize {
        match &self.char_offsets {
            None => char_index.min(self.source_code.len()),
            Some(offsets) => offsets
                .get(char_index)
                .copied()
                .unwrap_or(self.source_code.len()),
        }
    }

    /// Convert a `saphyr` span to a [`miette::SourceSpan`] measured in bytes.
    fn to_miette_span(&self, yaml_span: saphyr_parser::Span) -> SourceSpan {
        let start = self.byte_offset(yaml_span.start.index());
        let end = self.byte_offset(yaml_span.end.index());
        SourceSpan::new(start.into(), end.saturating_sub(start))
    }

    /// Create a [`miette::SourceSpan`] for the YAML element pointed to by the given JSON pointer.
    fn resolve_instance_span(&self, location: &Location) -> Option<miette::SourceSpan> {
        Some(self.to_miette_span(self.resolve_element(location)?.span))
    }

    /// Navigate to the YAML element at the given location.
    fn resolve_element(&self, location: &Location) -> Option<&MarkedYamlOwned> {
        let mut element = &self.marked_yaml;
        for segment in location.iter() {
            match segment {
                jsonschema::paths::LocationSegment::Property(name) => {
                    element = element.data.as_mapping_get(&name)?;
                }
                jsonschema::paths::LocationSegment::Index(index) => {
                    element = element.data.as_sequence_get(index)?;
                }
            }
        }
        Some(element)
    }

    /// Create a [`miette::SourceSpan`] for a mapping key at the given location.
    ///
    /// This is useful for errors about unexpected properties, where we want to highlight
    /// the key name rather than the value.
    fn resolve_key_span(&self, location: &Location, key: &str) -> Option<miette::SourceSpan> {
        let element = self.resolve_element(location)?;
        let mapping = element.data.as_mapping()?;
        for (k, _v) in mapping {
            if k.data.as_str() == Some(key) {
                return Some(self.to_miette_span(k.span));
            }
        }
        None
    }

    fn resolve_error_path(&self, path: &serde_path_to_error::Path) -> Option<miette::SourceSpan> {
        let location = provenance::location_of_error_path(path)?;
        self.resolve_instance_span(&location)
    }
}

/// Options for parsing configuration from YAML.
#[derive(Default)]
pub struct ParseYamlOptions {
    variables: Option<Box<dyn expansion::VariableProvider>>,
    injected: Vec<provenance::Injection>,
}

impl ParseYamlOptions {
    /// Configure the variable provider for expansion.
    ///
    /// ## Default
    /// By default, the [`EnvVariables`] provider is used, using environment variables available to
    /// the process.
    ///
    /// To disable variable expansion outright, provide the unit type:
    /// ```rust,ignore
    /// let options = options.variables(());
    /// ```
    ///
    /// [`EnvVariables`]: expansion::EnvVariables
    pub fn variables(mut self, variables: impl expansion::VariableProvider + 'static) -> Self {
        self.variables = Some(Box::new(variables));
        self
    }

    /// Supply values at configuration paths before expansion and validation.
    ///
    /// Read the environment variables or command-line flags in the caller and pass their values
    /// as [`provenance::Injection`] entries. An injected value can contain `${env.X}` references,
    /// which are expanded after injection.
    ///
    /// Path segments name object keys, outermost first. Missing containers are created as
    /// objects. `["items", "0"]` writes an object key named `"0"`. To override a list, inject a
    /// JSON array at the list's path.
    ///
    /// Validation errors for injected values name the environment variable or flag that
    /// supplied them. Repeated calls append injections.
    ///
    /// # Errors
    ///
    /// [`parse`](Self::parse) returns [`errors::ConfigError::InjectionRefused`] for an empty
    /// path, a non-object ancestor, a populated object at the target path, or injections with
    /// duplicate or overlapping paths.
    pub fn inject(mut self, injected: impl IntoIterator<Item = provenance::Injection>) -> Self {
        self.injected.extend(injected);
        self
    }

    pub fn parse<T: Configuration>(&self, text: &str) -> Result<T, errors::ConfigError> {
        parse_yaml(text, self)
    }
}

/// The unexpected key names an `AdditionalProperties` validation error reports, or `None` for any
/// other error kind.
///
/// `err.instance_path()` names the parent container for this error kind, not any one of these
/// keys — a caller that needs to point at a specific key builds its path from the parent path
/// plus one of these names.
fn additional_properties_unexpected<'a>(
    err: &'a jsonschema::ValidationError<'_>,
) -> Option<&'a [String]> {
    match err.kind() {
        ValidationErrorKind::AdditionalProperties { unexpected } => Some(unexpected),
        _ => None,
    }
}

/// Resolve the source span for a validation error.
///
/// For most errors, this returns the span of the value that failed validation.
/// For `AdditionalProperties` errors, this returns the span of the unexpected key name,
/// which provides better error highlighting.
///
/// Returns `None` when no span could be resolved at all, rather than a zero-length fallback: the
/// caller needs to tell "resolved to an empty span" apart from "didn't resolve", since only the
/// latter needs a schema-only fallback to check whether the error is still secret.
fn resolve_schema_error_span(
    location_data: &YamlLocationData,
    err: &jsonschema::ValidationError<'_>,
) -> Option<SourceSpan> {
    // For AdditionalProperties errors, highlight the unexpected key name
    if let Some(first_unexpected) = additional_properties_unexpected(err).and_then(|u| u.first())
        && let Some(span) = location_data.resolve_key_span(err.instance_path(), first_unexpected)
    {
        return Some(span);
    }

    // TODO(@goto-bus-stop): We can further special case;
    // in particular for `anyOf` constraints, we can pick the most suitable error to
    // display based on its inner errors (eg. the inner error that is NOT `additionalProperties`)

    // Default: highlight the value at the instance path
    location_data.resolve_instance_span(err.instance_path())
}

/// Split an `AdditionalProperties` error when its unexpected keys have different sources.
///
/// Returns `None` when all keys share a source and can use one diagnostic.
fn split_additional_properties<'p>(
    err: &jsonschema::ValidationError<'_>,
    unexpected: &[String],
    injected: &'p provenance::ProvenanceMap,
    schema: &serde_json::Value,
    location_data: &YamlLocationData,
    redaction: &Redaction,
) -> Option<Vec<Box<dyn Diagnostic + Send + Sync + 'static>>> {
    // Every key shares the document as its source when nothing was injected at all.
    if injected.is_empty() {
        return None;
    }
    let sources: Vec<Option<&'p provenance::Provenance>> = unexpected
        .iter()
        .map(|name| injected.lookup(&key_pointer(err, name)))
        .collect();

    // Handle an empty key list without indexing into it.
    let first = *sources.first()?;

    // Distinct injected sources need separate diagnostics too.
    if sources.iter().all(|source| *source == first) {
        return None;
    }

    Some(
        std::iter::zip(unexpected, sources)
            .map(|(name, source)| {
                let message =
                    format!("Additional properties are not allowed ('{name}' was unexpected)");
                match source {
                    Some(source) => Box::new(errors::InjectedValueError {
                        message,
                        provenance: source.to_string(),
                    })
                        as Box<dyn Diagnostic + Send + Sync + 'static>,
                    // Apply the same redaction rules to split and combined errors.
                    None => Box::new(document_validation_error(
                        err,
                        &err.instance_path().join(name.as_str()),
                        schema,
                        redaction,
                        location_data.resolve_key_span(err.instance_path(), name),
                        message,
                    )) as Box<dyn Diagnostic + Send + Sync + 'static>,
                }
            })
            .collect(),
    )
}

/// The instance pointer for one property of the object a validation error was reported against.
fn key_pointer(err: &jsonschema::ValidationError<'_>, name: &str) -> String {
    err.instance_path().join(name).to_string()
}

/// The injection a validation error should be attributed to, or `None` when the value it points
/// at came from the document.
fn resolve_provenance<'p>(
    injected: &'p provenance::ProvenanceMap,
    err: &jsonschema::ValidationError<'_>,
) -> Option<&'p provenance::Provenance> {
    // `instance_path()` identifies the parent object. The unexpected keys share a source
    // because `split_additional_properties` has already separated mixed sources.
    if let Some(name) = additional_properties_unexpected(err).and_then(|keys| keys.first()) {
        return injected.lookup(&key_pointer(err, name));
    }

    injected.lookup(err.instance_path().as_str())
}

/// Whether the message can serialize descendants of the error's instance path.
fn schema_error_embeds_subtree(kind: &ValidationErrorKind) -> bool {
    matches!(
        kind,
        ValidationErrorKind::AnyOf { .. }
            | ValidationErrorKind::OneOfNotValid { .. }
            | ValidationErrorKind::OneOfMultipleValid { .. }
            | ValidationErrorKind::Type { .. }
            | ValidationErrorKind::Enum { .. }
            | ValidationErrorKind::Constant { .. }
            | ValidationErrorKind::MinItems { .. }
            | ValidationErrorKind::MaxItems { .. }
            | ValidationErrorKind::UniqueItems
            | ValidationErrorKind::Contains
            | ValidationErrorKind::MinProperties { .. }
            | ValidationErrorKind::MaxProperties { .. }
            | ValidationErrorKind::Not { .. }
            | ValidationErrorKind::FalseSchema
            // Not reachable while every schema is 2020-12, where `additionalItems` is not a
            // keyword. Listed because it is the same shape as the others -- its message prints the
            // offending array elements at a label that is the array enclosing them -- and it
            // becomes reachable as soon as a caller can supply a draft-07 schema, where a tuple is
            // `items` plus `additionalItems`.
            | ValidationErrorKind::AdditionalItems { .. }
    )
}

/// The diagnostic for a schema error whose value came from the document: `message`, labelled at
/// `resolved`, with the message replaced by a non-committal one when printing it would give away
/// a secret.
///
/// `path` is the schema path of the value the message is actually about -- for a split
/// `AdditionalProperties` error this is one unexpected key, not `err.instance_path()`, which
/// names the parent object. `resolved` is that value's span in the document, or `None` when its
/// path resolved to no span at all.
fn document_validation_error(
    err: &jsonschema::ValidationError<'_>,
    path: &Location,
    schema: &serde_json::Value,
    redaction: &Redaction,
    resolved: Option<SourceSpan>,
    message: String,
) -> errors::ValidationError {
    let label = resolved.unwrap_or_else(empty_span);
    // `resolved.is_none()` means the label never resolved to a real span at all, so
    // `redaction.is_secret(label)` — which only checks spans `walk` actually recorded — has
    // nothing to compare against and would wrongly say "not secret". Fall back to walking the
    // schema along the error's own path directly.
    let is_secret = if schema_error_embeds_subtree(err.kind()) {
        redaction.is_secret_or_encloses_one(label)
    } else {
        redaction.is_secret(label)
    } || (resolved.is_none() && is_secret_schema_path(schema, path));
    errors::ValidationError {
        label: redaction.map_span(label),
        message: if is_secret {
            format!("value failed schema validation ({})", err.kind().keyword())
        } else {
            message
        },
    }
}

/// The JSON value at `path` in `instance`, including the document root when `path` is empty.
/// `serde_json::Value::pointer` treats `""` as the root, matching jsonschema's instance path.
fn instance_value<'a>(
    instance: &'a serde_json::Value,
    path: &Location,
) -> Option<&'a serde_json::Value> {
    instance.pointer(path.as_str())
}

/// Schema-error text for an injected value: `jsonschema`'s `.masked()` first, then the same
/// quote check as a deserialize failure, for kinds whose masked form still embeds the instance
/// (`Custom`, `PropertyNames`, …).
fn withheld_injected_schema_message(
    err: &jsonschema::ValidationError<'_>,
    schema: &serde_json::Value,
    raw_value: Option<&serde_json::Value>,
) -> String {
    let message = err.masked().to_string();
    if secrets::injected_message_quotes_value(schema, err.instance_path(), &message, raw_value) {
        format!("value failed schema validation ({})", err.kind().keyword())
    } else {
        message
    }
}

pub fn parse_yaml<T: Configuration>(
    text: &str,
    options: &ParseYamlOptions,
) -> Result<T, errors::ConfigError> {
    let location_data = YamlLocationData::parse(text)?;
    // `export_json_schema::<T>()` only depends on `T`, not on anything parsed from `text`, so it
    // can run up front: every branch below needs it to find secret paths.
    let schema = export_json_schema::<T>();

    // Which spans hold secrets depends only on the schema and the parsed document, and both are
    // fixed by this point, so one `Redaction` serves every error path below -- including the ones
    // that report before a JSON instance exists.
    let redaction = Redaction::compute(&location_data, &schema);

    let instance = serde_yaml::from_str(text)?;
    let mut raw_instance: serde_json::Value = if matches!(instance, serde_yaml::Value::Null) {
        serde_json::Value::Object(Default::default())
    } else {
        yaml_to_json(&location_data, LazyLocation::new(), instance).map_err(|mut err| {
            let (source_code, label) = match &mut err {
                YamlToJsonError::InvalidNumberError { source_code, label }
                | YamlToJsonError::InvalidMappingError { source_code, label } => {
                    (source_code, label)
                }
            };
            *source_code = redaction.source_code();
            *label = redaction.map_span(*label);
            err
        })?
    };

    // Injected values (from an environment variable or a CLI flag) are written before expansion.
    // An injected value containing `${env.X}` is therefore still expanded.
    let (injected, refused) = provenance::inject(&mut raw_instance, &options.injected);
    if !refused.is_empty() {
        return Err(ConfigError::InjectionRefused {
            errors: refused
                .into_iter()
                .map(|item| errors::InjectionRefusedError {
                    message: item.to_string(),
                })
                .collect(),
        });
    }

    if let Some(variables) = options.variables.as_deref()
        && let Err(mut err) = expansion::expand(
            &mut raw_instance,
            variables,
            Some(&location_data),
            &injected,
        )
    {
        err.source_code = redaction.source_code();
        for kind in &mut err.errors {
            let span = match kind {
                ExpandErrorKind::NotPresent { span, .. }
                | ExpandErrorKind::InvalidExpansion { span }
                | ExpandErrorKind::NotUnicode { span }
                | ExpandErrorKind::UnprefixedExpansion { span, .. } => span,
                // Attributed to an injection instead of a document location, so there is no span
                // to carry over to the redacted copy.
                ExpandErrorKind::InjectedNotPresent { .. }
                | ExpandErrorKind::InjectedInvalid { .. } => continue,
            };
            *span = redaction.map_span(*span);
        }
        return Err(err.into());
    }

    let validator = jsonschema::validator_for(&schema).expect("schema is known to be valid");
    let schema_errors = validator.iter_errors(&raw_instance).collect::<Vec<_>>();
    if !schema_errors.is_empty() {
        // Schema validation runs on the untyped `raw_instance`, before any field has become a
        // `Redacted<T>`. `Redaction` is what stands in for it here: it finds the same secret
        // paths from the schema annotation `Redacted<T>`'s `JsonSchema` impl adds, so a secret
        // value is scrubbed from both the message and the document snippet even though no
        // `Redacted<T>` exists yet to do it itself.
        let mut errors: Vec<Box<dyn Diagnostic + Send + Sync + 'static>> = Vec::new();
        for err in schema_errors {
            if let Some(unexpected) = additional_properties_unexpected(&err)
                && let Some(split) = split_additional_properties(
                    &err,
                    unexpected,
                    &injected,
                    &schema,
                    &location_data,
                    &redaction,
                )
            {
                errors.extend(split);
                continue;
            }
            match resolve_provenance(&injected, &err) {
                None => {
                    // A document container can include injected children that its YAML spans
                    // cannot account for. Mask the message before it serializes those values.
                    let sources: std::collections::BTreeSet<_> =
                        if schema_error_embeds_subtree(err.kind()) {
                            injected
                                .descendants(err.instance_path().as_str())
                                .map(ToString::to_string)
                                .collect()
                        } else {
                            Default::default()
                        };
                    let message = if sources.is_empty() {
                        err.to_string()
                    } else {
                        withheld_injected_schema_message(
                            &err,
                            &schema,
                            instance_value(&raw_instance, err.instance_path()),
                        )
                    };
                    let diagnostic = document_validation_error(
                        &err,
                        err.instance_path(),
                        &schema,
                        &redaction,
                        resolve_schema_error_span(&location_data, &err),
                        message,
                    );
                    if sources.is_empty() {
                        errors.push(Box::new(diagnostic));
                    } else {
                        errors.push(Box::new(errors::InjectedDiagnostic {
                            inner: Box::new(diagnostic),
                            provenance: sources.into_iter().collect::<Vec<_>>().join("\n"),
                        }));
                    }
                }
                // Apply schema masking, then check for injected contents still present in the message,
                // including text from custom keywords.
                Some(source) => errors.push(Box::new(errors::InjectedValueError {
                    message: withheld_injected_schema_message(
                        &err,
                        &schema,
                        instance_value(&raw_instance, err.instance_path()),
                    ),
                    provenance: source.to_string(),
                })),
            }
        }
        return Err(ConfigError::ValidationError(ValidationErrors {
            source_code: redaction.source_code(),
            errors,
        }));
    }

    // XXX(@goto-bus-stop): it would be nice to accumulate errors here, for example with https://docs.rs/serdev
    let instance: T = match serde_path_to_error::deserialize(&raw_instance) {
        Ok(instance) => instance,
        Err(err) => {
            // Types such as `Url` and `Duration` validate their string contents during deserialization.
            // Use the error path to find the injection source.
            let location = provenance::location_of_error_path(err.path());
            let pointer = location.as_ref().map(Location::to_string);
            let source = pointer
                .as_deref()
                .and_then(|pointer| injected.lookup(pointer))
                .cloned();
            return Err(match source {
                Some(source) => {
                    // Check custom deserialization messages for injected contents before reporting them.
                    let raw_value = pointer.as_deref().and_then(|p| raw_instance.pointer(p));
                    let inner = err.inner().to_string();
                    let quotes_value = location.as_ref().is_some_and(|location| {
                        secrets::injected_message_quotes_value(&schema, location, &inner, raw_value)
                    });
                    ConfigError::InjectedValue(errors::InjectedValueError {
                        message: if quotes_value {
                            "failed to parse value".to_string()
                        } else {
                            format!("failed to parse value: {inner}")
                        },
                        provenance: source.to_string(),
                    })
                }
                None => {
                    // `Redacted<T>` already scrubs this error's message (`err`); it can't scrub
                    // `source_code`, the whole document attached for the snippet miette renders
                    // around `label`. Redact that here instead, so the value the message withheld
                    // doesn't reappear a few lines down in the same report.
                    let label = location_data.resolve_error_path(err.path());
                    ConfigError::InvalidValue {
                        source_code: redaction.source_code(),
                        label: redaction.map_span_option(label),
                        error: err.into_inner(),
                    }
                }
            });
        }
    };

    let mut errors = vec![];
    let context = validate::ValidationContext {
        location_data: &location_data,
        injected: &injected,
        json_instance: &raw_instance,
        schema: &schema,
        redaction: &redaction,
    };
    instance.validate(ErrorCollector::new(&context, &mut errors));
    if !errors.is_empty() {
        // Every reported error already carries a span mapped onto the redacted document —
        // `ErrorCollector::span()` does that at the point the error is built, whether the caller
        // used `report_simple` or built their own diagnostic via `report` — and `report_simple`
        // additionally scrubs its own message when it quotes a secret value. Only the batch's
        // shared `source_code` remains to attach here.
        return Err(ConfigError::ValidationError(ValidationErrors {
            source_code: redaction.source_code(),
            errors,
        }));
    }

    Ok(instance)
}

#[cfg(test)]
mod tests {
    use crate::YamlLocationData;
    use jsonschema::paths::Location;

    #[test]
    fn json_schema_instance_path() {
        let yaml = YamlLocationData::parse(
            r#"
            core:
            - a: { c: "/core/0/a/c" }
            - b: { c: 2 }
        "#,
        )
        .expect("valid YAML");

        assert_eq!(
            yaml.resolve_instance_span(&Location::new().join("core").join(1)),
            Some(miette::SourceSpan::new(71.into(), 20)),
        );
        assert_eq!(
            yaml.resolve_instance_span(&Location::new().join("core").join(1).join("b")),
            Some(miette::SourceSpan::new(74.into(), 7)),
        );
        assert_eq!(
            yaml.resolve_instance_span(&Location::new().join("core").join(0).join("a").join("c")),
            Some(miette::SourceSpan::new(41.into(), 14)),
        );
        assert_eq!(
            yaml.resolve_instance_span(&Location::new().join("core").join(2)),
            None,
        );
    }

    #[test]
    fn empty_yaml_string_empty_yaml_location_data() {
        assert_eq!(
            YamlLocationData::parse("").unwrap(),
            YamlLocationData::empty()
        );
    }

    #[test]
    fn a_custom_schema_message_that_quotes_the_instance_is_withheld() {
        let secret = serde_json::json!("super-secret-value");
        let err = jsonschema::ValidationError::custom(format!("got {secret}"));
        let message =
            super::withheld_injected_schema_message(&err, &serde_json::json!({}), Some(&secret));
        assert!(
            !message.contains("super-secret-value"),
            "the instance must not reach the diagnostic: {message}"
        );
        assert!(
            message.contains("schema validation"),
            "expected the non-committal stand-in, got: {message}"
        );
    }
}
