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
//! Some products let a value reach a configuration path some other way, such as an environment
//! variable or a command-line flag that overrides what the document says. Use
//! [`ParseYamlOptions::inject`] to describe values like that; see the [`provenance`] module for a
//! worked example and how such a value is diagnosed on failure.
//!
//! # Overriding the generated schema
//!
//! [`ParseYamlOptions::schema`] validates against a schema you supply, in place of the one
//! generated for `T`. [`ParseYamlOptions::draft`] pins the draft it is validated under.
//!
//! # Reshaping the document before validation
//!
//! [`ParseYamlOptions::transform`] rewrites the parsed document before injection, expansion, and
//! validation run — the seam a migration from an older configuration format needs, since its
//! output has to be what gets validated, not the document that comes out the other end.
//!
//! # Reading the whole document
//!
//! [`parse_yaml_with_document`] returns the validated document as JSON alongside `T`, for a
//! caller that needs to inspect configuration generically rather than field by field —
//! [`Document::secret_paths`] names every path in it a [`apollo_redaction::Redacted`] field
//! covers.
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
// `#[configuration]` expands to paths rooted at `apollo_configuration`. Inside the crate that
// defines it that name is not in the extern prelude, so the unit tests using the macro need the
// crate aliased to itself.
#[cfg(test)]
extern crate self as apollo_configuration;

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

/// A version of the JSON Schema specification. Pass one to [`ParseYamlOptions::draft`] to fix the
/// draft a schema is validated under.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Draft {
    /// JSON Schema Draft 4.
    Draft4,
    /// JSON Schema Draft 6.
    Draft6,
    /// JSON Schema Draft 7.
    Draft7,
    /// JSON Schema Draft 2019-09.
    Draft201909,
    /// JSON Schema Draft 2020-12.
    Draft202012,
}

impl Draft {
    fn to_jsonschema(self) -> jsonschema::Draft {
        match self {
            Draft::Draft4 => jsonschema::Draft::Draft4,
            Draft::Draft6 => jsonschema::Draft::Draft6,
            Draft::Draft7 => jsonschema::Draft::Draft7,
            Draft::Draft201909 => jsonschema::Draft::Draft201909,
            Draft::Draft202012 => jsonschema::Draft::Draft202012,
        }
    }
}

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

/// A [`ParseYamlOptions::transform`] hook, together with the name it is diagnosed under.
type Transform = (String, Box<dyn Fn(serde_json::Value) -> serde_json::Value>);

/// Options for parsing configuration from YAML.
#[derive(Default)]
pub struct ParseYamlOptions {
    variables: Option<Box<dyn expansion::VariableProvider>>,
    injected: Vec<provenance::Injection>,
    transform: Option<Transform>,
    schema: Option<serde_json::Value>,
    draft: Option<Draft>,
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

    /// Write values at configuration paths before parsing, as if a caller had set them in the
    /// document — for example, values that an environment variable or a command-line flag
    /// supplied outside the document.
    ///
    /// This is for a value the operator wrote nowhere: you read the variable or the flag, decide
    /// which path it corresponds to, and pass it here. Writing `${env.X}` in the document is the
    /// other mechanism, and needs nothing from this method — the key is already in the document,
    /// with a line a diagnostic can point at. The [`provenance`] module has the longer version.
    ///
    /// Injections are applied before expansion, so an injected value containing `${env.X}` is
    /// still expanded.
    ///
    /// An injected value replaces whatever the document has at that path. A validation error on it
    /// names its real source instead of pointing at a location in the document, since it has none.
    ///
    /// An injection whose path conflicts with a non-object value already there is refused rather
    /// than overwriting it: [`parse`](Self::parse) returns [`errors::ConfigError::InjectionRefused`]
    /// instead of writing over it. The conflicting value can be the document's own structure, or
    /// an earlier injection from the same call.
    ///
    /// Adds to whatever was injected before, so a caller assembling overrides from more than one
    /// source -- environment variables and command-line flags, say -- can call this once per
    /// source.
    pub fn inject(mut self, injected: Vec<provenance::Injection>) -> Self {
        self.injected.extend(injected);
        self
    }

    /// Rewrite the parsed document before injection, expansion, and validation run, so
    /// `transform`'s output — not the text the user wrote — is what gets validated.
    ///
    /// Use this for a migration that has to run *inside* the parsing pipeline rather than after
    /// it: something that reshapes an older configuration format into the shape `T`'s schema
    /// expects, before that schema ever sees the document. A consumer that only needs to inspect
    /// the finished document, without changing what gets validated, wants
    /// [`parse_with_document`](Self::parse_with_document) instead.
    ///
    /// `name` identifies the transform in a diagnostic on a value it wrote or moved, since that
    /// value has no span in the document to point at instead.
    ///
    /// Only one transform can be set per parse; compose several migrations into a single closure
    /// if a document needs more than one.
    pub fn transform(
        mut self,
        name: impl Into<String>,
        transform: impl Fn(serde_json::Value) -> serde_json::Value + 'static,
    ) -> Self {
        self.transform = Some((name.into(), Box::new(transform)));
        self
    }

    /// Validate against this schema instead of the one [`export_json_schema`] generates for `T`.
    ///
    /// Use this when `T`'s generated schema needs a change [`export_json_schema`] itself has no
    /// option for — for example, patching `additionalProperties: false` onto a type that
    /// flattens another struct with `#[serde(flatten)]`, which rules out `deny_unknown_fields`.
    /// Call `export_json_schema::<T>()`, edit the result, and pass it here.
    ///
    /// # Errors
    /// [`parse`](Self::parse) returns [`errors::ConfigError::InvalidSchema`] when the schema is
    /// not valid against the JSON Schema meta-schema.
    pub fn schema(mut self, schema: serde_json::Value) -> Self {
        self.schema = Some(schema);
        self
    }

    /// Validate against this JSON Schema draft.
    ///
    /// ## Default
    /// By default the draft comes from the schema's own `$schema` keyword. A schema without that
    /// keyword is validated as draft 2020-12. Set this when the schema needs a specific draft
    /// whatever its `$schema` keyword says.
    pub fn draft(mut self, draft: Draft) -> Self {
        self.draft = Some(draft);
        self
    }

    pub fn parse<T: Configuration>(&self, text: &str) -> Result<T, errors::ConfigError> {
        parse_yaml(text, self)
    }

    /// Parse, and report every path a configuration value was injected at rather than read from
    /// the document.
    ///
    /// Test-only: the provenance map exists so diagnostics can name the environment variable or
    /// flag behind a value, not as a surface for callers to read back. Nothing outside this
    /// crate's own tests has a reason to see it.
    #[cfg(test)]
    pub(crate) fn parse_with_provenance<T: Configuration>(
        &self,
        text: &str,
    ) -> Result<(T, provenance::ProvenanceMap), errors::ConfigError> {
        parse_yaml_with_provenance(text, self)
    }

    /// Same as [`parse`](Self::parse), but also returns the document that was validated, as JSON.
    ///
    /// Use this when a caller needs to inspect the whole configuration generically — walking every
    /// value with a JSONPath-style query, say — rather than reading it field by field through `T`.
    ///
    /// The document is the same JSON instance schema validation ran against: injected values,
    /// transformed values, and `${...}` expansion are all applied, but a field's
    /// `#[config(default = ...)]` is not — that default is filled in by `T`'s own `Deserialize`
    /// impl, one step after this document is captured, so an omitted field is simply absent here
    /// rather than holding the value `T` ends up with.
    ///
    /// ```rust
    /// use apollo_configuration::ParseYamlOptions;
    /// use apollo_configuration::configuration;
    /// use serde_json::json;
    ///
    /// #[configuration]
    /// struct Config {
    ///     #[config(default = "https://default/".to_string())]
    ///     endpoint: String,
    /// }
    ///
    /// let (config, document): (Config, _) =
    ///     ParseYamlOptions::default().parse_with_document("{}").unwrap();
    ///
    /// assert_eq!(config.endpoint, "https://default/");
    /// // `endpoint` was never written, so the document doesn't have it either.
    /// assert_eq!(document.value(), &json!({}));
    /// ```
    pub fn parse_with_document<T: Configuration>(
        &self,
        text: &str,
    ) -> Result<(T, Document), errors::ConfigError> {
        parse_yaml_with_document(text, self)
    }
}

/// The document [`ParseYamlOptions::parse_with_document`] validated, as JSON.
///
/// Every path a [`apollo_redaction::Redacted`] field covers is named by [`Document::secret_paths`]
/// — [`Document::value`] itself holds the real, unredacted values throughout, since redaction only
/// ever applies to a diagnostic's own snippet, never to a successfully parsed document.
#[derive(Debug, Clone)]
pub struct Document {
    value: serde_json::Value,
    secret_pointers: Vec<String>,
}

impl Document {
    /// The validated configuration, as JSON.
    pub fn value(&self) -> &serde_json::Value {
        &self.value
    }

    /// Every path in [`Document::value`] a [`apollo_redaction::Redacted`] field covers, as a JSON
    /// pointer.
    ///
    /// Check a path a generic walk over [`Document::value`] is about to log, export, or display
    /// against this list first — nothing about the document itself marks a value as sensitive
    /// once it has been read out as plain JSON.
    pub fn secret_paths(&self) -> impl Iterator<Item = &str> {
        self.secret_pointers.iter().map(String::as_str)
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

/// Split a combined `AdditionalProperties` error into one diagnostic per unexpected key, when the
/// keys did not all come from the same place.
///
/// `jsonschema` reports every unrecognized key in an object as a single error, and a single error
/// gets a single verdict. With one key injected and another a typo in the document, that verdict
/// re-labels the operator's own typo as something the environment set — and drops the span that
/// would let them find it. Returns `None` when every key shares a source, where the combined
/// error is already right and reads better.
fn split_additional_properties(
    err: &jsonschema::ValidationError<'_>,
    unexpected: &[String],
    injected: &provenance::ProvenanceMap,
    location_data: &YamlLocationData,
    redaction: &Redaction,
) -> Option<Vec<Box<dyn Diagnostic + Send + Sync + 'static>>> {
    let source_of = |name: &str| {
        let key_path = format!(
            "{}/{}",
            err.instance_path(),
            provenance::escape_pointer_segment(name)
        );
        injected.lookup(&key_path).cloned()
    };

    // `resolve_schema_error_span` guards the same list with `.first()`, so a non-empty
    // `unexpected` is not an invariant this file assumes elsewhere. Indexing would turn a
    // configuration error into a panic inside `parse_yaml`.
    let first = source_of(unexpected.first()?);

    // Compared by source, not merely by whether one exists: two keys set by two *different*
    // sources do not share a source, and leaving them combined names only whichever the lookup
    // reached first -- pointing an operator chasing one key at the other's variable.
    if unexpected.iter().all(|name| source_of(name) == first) {
        return None;
    }

    Some(
        unexpected
            .iter()
            .map(|name| {
                let message =
                    format!("Additional properties are not allowed ('{name}' was unexpected)");
                match source_of(name) {
                    Some(source) => Box::new(errors::InjectedValueError {
                        message,
                        provenance: source.to_string(),
                    })
                        as Box<dyn Diagnostic + Send + Sync + 'static>,
                    None => {
                        let label = location_data
                            .resolve_key_span(err.instance_path(), name)
                            .unwrap_or_else(empty_span);
                        // The unsplit path masks a message whose label sits inside a secret, and
                        // splitting must not lose that: a key inside a `Redacted<T>` region would
                        // otherwise render in full as soon as a sibling key's differing
                        // provenance forced the split.
                        let message = if redaction.is_secret(label) {
                            format!("value failed schema validation ({})", err.kind().keyword())
                        } else {
                            message
                        };
                        Box::new(errors::ValidationError {
                            label: redaction.map_span(label),
                            message,
                        }) as Box<dyn Diagnostic + Send + Sync + 'static>
                    }
                }
            })
            .collect(),
    )
}

/// Resolve where the value a validation error points at came from: the document, at the span
/// [`resolve_schema_error_span`] would otherwise report, or an injected or transformed source
/// recorded before parsing.
fn resolve_provenance(
    provenance_map: &provenance::ProvenanceMap,
    err: &jsonschema::ValidationError<'_>,
    label: miette::SourceSpan,
) -> provenance::Provenance {
    // For `AdditionalProperties` errors, `instance_path()` names the parent container, not any of
    // the unexpected keys — the same quirk `resolve_schema_error_span` above works around. Check
    // every unexpected key's own path: jsonschema reports every unrecognized key in the object as
    // one combined error, so an injected key that isn't the first one listed would otherwise be
    // missed and the whole error misattributed to the document.
    if let Some(unexpected) = additional_properties_unexpected(err) {
        for name in unexpected {
            let key_path = format!(
                "{}/{}",
                err.instance_path(),
                provenance::escape_pointer_segment(name)
            );
            if let Some(source) = provenance_map.lookup(&key_path) {
                return source.clone();
            }
        }
    }

    provenance_map.resolve(&err.instance_path().to_string(), || label)
}

fn invalid_schema(err: impl ToString) -> ConfigError {
    ConfigError::InvalidSchema(errors::InvalidSchemaError {
        message: err.to_string(),
    })
}

/// Describe an injection [`provenance::inject`] refused because its path conflicts with an
/// existing value, naming the source that set it and the ancestor path already occupied by a
/// non-object value.
///
/// The occupied path isn't always the injection's own path — injecting `a.b.c` when the document
/// already has a string at `a.b` is refused at `a.b`, not `a.b.c` — so the two are named
/// separately. The occupied value isn't always the document's either: two injections in the same
/// call can conflict with each other, in which case the message names the earlier injection
/// instead of blaming the document for it.
fn injection_refused_message(item: &provenance::RefusedInjection) -> String {
    // An injection with no path at all is refused before the document is consulted, so the
    // conflict wording below would name a document shape that had nothing to do with it -- and
    // render the path as empty backticks.
    if item.injection.path.is_empty() {
        return format!(
            "{} was given no configuration path to write to",
            item.injection.provenance.phrase()
        );
    }
    let path = item.injection.path.join(".");
    let conflict_path = item.conflict_path.join(".");

    if let provenance::RefusalReason::Overlap = item.reason {
        return match item
            .conflict_source
            .as_ref()
            .and_then(provenance::Provenance::as_injection_source)
        {
            Some(source) => format!(
                "{} sets `{path}`, which overlaps `{conflict_path}`, already set by {}",
                item.injection.provenance.phrase(),
                source.phrase(),
            ),
            None => format!("`{path}` overlaps `{conflict_path}`, which was also set"),
        };
    }

    if let provenance::RefusalReason::Duplicate = item.reason {
        return match item
            .conflict_source
            .as_ref()
            .and_then(provenance::Provenance::as_injection_source)
        {
            Some(source) => format!(
                "{} and {} both set `{path}`",
                source.phrase(),
                item.injection.provenance.phrase(),
            ),
            None => format!("`{path}` was set more than once"),
        };
    }
    match item
        .conflict_source
        .as_ref()
        .and_then(provenance::Provenance::as_injection_source)
    {
        Some(source) => format!(
            "{} sets `{path}`, but {} already set a non-object value at `{conflict_path}`",
            item.injection.provenance.phrase(),
            source.phrase(),
        ),
        None => {
            let conflict = if item.conflict_path.is_empty() {
                "the document itself".to_string()
            } else {
                format!("`{conflict_path}`")
            };
            format!(
                "{} sets `{path}`, but the document already has a non-object value at {conflict}",
                item.injection.provenance.phrase()
            )
        }
    }
}

/// Whether `message` quotes any part of the value written at the failing path.
///
/// A `Deserialize` impl or a validator is free to embed what it was given in its own message --
/// `regex::Error` does exactly this -- so a message that quotes an injected value has to be
/// withheld. What it must not do is edit the message: the value can be a single character, or a
/// word this crate uses in its own wording, and substituting inside the text mangles it.
///
/// Every string leaf of the value counts, not just a string at the top: an injected object or
/// array carries its strings inside, and `Injection::env`/`cli_flag` accept any
/// [`serde_json::Value`]. An empty string never counts -- every message contains it, and a value
/// that holds nothing has nothing to give away.
pub(crate) fn message_quotes_injected_value(
    message: &str,
    raw_value: Option<&serde_json::Value>,
) -> bool {
    quotes_leaf(message, raw_value, false)
}

/// Whether `message` quotes any part of the value written at the failing path, counting numbers
/// and booleans as well as strings.
///
/// Use this for a field the schema marks secret, and [`message_quotes_injected_value`] otherwise.
/// A scalar's text is short and often unremarkable -- an injected `1` matches almost any message
/// that mentions a number -- so counting scalars withholds messages that give nothing away. That
/// is the right trade only once the field is known to hold a secret, which is the same condition
/// the document-sourced path checks with [`Redaction::is_secret`] before it masks.
pub(crate) fn message_quotes_injected_secret(
    message: &str,
    raw_value: Option<&serde_json::Value>,
) -> bool {
    quotes_leaf(message, raw_value, true)
}

fn quotes_leaf(message: &str, raw_value: Option<&serde_json::Value>, scalars: bool) -> bool {
    fn walk(value: &serde_json::Value, scalars: bool, found: &mut dyn FnMut(&str) -> bool) -> bool {
        match value {
            serde_json::Value::String(text) => !text.is_empty() && found(text),
            serde_json::Value::Array(items) => items.iter().any(|item| walk(item, scalars, found)),
            serde_json::Value::Object(map) => map.values().any(|item| walk(item, scalars, found)),
            serde_json::Value::Number(number) => scalars && found(&number.to_string()),
            serde_json::Value::Bool(boolean) => scalars && found(&boolean.to_string()),
            // A null leaf renders as `null`, which carries nothing of the value away.
            serde_json::Value::Null => false,
        }
    }

    raw_value.is_some_and(|value| walk(value, scalars, &mut |leaf| message.contains(leaf)))
}

pub fn parse_yaml<T: Configuration>(
    text: &str,
    options: &ParseYamlOptions,
) -> Result<T, errors::ConfigError> {
    parse_yaml_inner(text, options).map(|parsed| parsed.value)
}

/// Same as [`parse_yaml`], but also returns every path a configuration value was injected or
/// transformed at rather than read from the document.
///
/// Test-only, like [`ParseYamlOptions::parse_with_provenance`] which calls it: the provenance map
/// is consumed inside `parse_yaml_inner` to build diagnostics, and nothing in the crate needs it
/// handed back.
#[cfg(test)]
pub(crate) fn parse_yaml_with_provenance<T: Configuration>(
    text: &str,
    options: &ParseYamlOptions,
) -> Result<(T, provenance::ProvenanceMap), errors::ConfigError> {
    parse_yaml_inner(text, options).map(|parsed| (parsed.value, parsed.provenance))
}

/// Same as [`parse_yaml`], but also returns the document that was validated, as JSON — see
/// [`ParseYamlOptions::parse_with_document`] for what it does and does not reflect.
pub fn parse_yaml_with_document<T: Configuration>(
    text: &str,
    options: &ParseYamlOptions,
) -> Result<(T, Document), errors::ConfigError> {
    parse_yaml_inner(text, options).map(|parsed| {
        let secret_pointers = secrets::secret_pointers(&parsed.schema, &parsed.document);
        (
            parsed.value,
            Document {
                value: parsed.document,
                secret_pointers,
            },
        )
    })
}

/// Everything one parse produces, so [`parse_yaml`], [`parse_yaml_with_provenance`], and
/// [`parse_yaml_with_document`] can each keep only the piece their caller asked for, without
/// running the parse itself more than once.
struct Parsed<T> {
    value: T,
    /// The JSON instance schema validation and deserialization both ran against. See
    /// [`ParseYamlOptions::parse_with_document`] for what it does and does not reflect.
    document: serde_json::Value,
    /// The schema `document` was validated against — `T`'s generated schema, or the one
    /// [`ParseYamlOptions::schema`] supplied. Kept alongside `document` so
    /// [`parse_yaml_with_document`] can find its secret paths without regenerating the schema.
    schema: serde_json::Value,
    /// Only read by the test-only [`parse_yaml_with_provenance`]; the diagnostics that need this
    /// map consume it inside `parse_yaml_inner` before this value is built.
    #[cfg_attr(not(test), allow(dead_code))]
    provenance: provenance::ProvenanceMap,
}

fn parse_yaml_inner<T: Configuration>(
    text: &str,
    options: &ParseYamlOptions,
) -> Result<Parsed<T>, errors::ConfigError> {
    let location_data = YamlLocationData::parse(text)?;
    // The schema depends only on `T`, or on what the caller supplied, never on anything parsed
    // from `text`, so it can be settled up front: every branch below needs it to find secret
    // paths.
    let generated;
    let schema = match &options.schema {
        Some(schema) => {
            jsonschema::meta::validate(schema).map_err(invalid_schema)?;
            schema
        }
        None => {
            generated = export_json_schema::<T>();
            &generated
        }
    };

    // Which spans hold secrets depends only on the schema and the parsed document, and both are
    // fixed by this point, so one `Redaction` serves every error path below -- including the ones
    // that report before a JSON instance exists.
    let redaction = Redaction::compute(&location_data, schema);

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

    // `ParseYamlOptions::transform` reshapes the document before anything else touches it, so its
    // output — not the text the user wrote — is what injection, expansion, and validation all see.
    // Diffing against the pre-transform instance is how a path the transform touched gets
    // `Provenance::Transformed` instead of a span into a document that may no longer have anything
    // at that path.
    let transform_provenance = match &options.transform {
        Some((name, transform)) => {
            let before = raw_instance.clone();
            raw_instance = transform(raw_instance);
            provenance::diff_transformed(&before, &raw_instance, name)
        }
        None => provenance::ProvenanceMap::default(),
    };
    // A transform can move a secret to a path the document as written has nothing at, which the
    // walk above — driven by the document — never visits. Recomputing against the transformed
    // document finds those, by matching the value the transform carried over.
    let redaction = match &options.transform {
        Some(_) => Redaction::compute_with_document(&location_data, schema, &raw_instance),
        None => redaction,
    };

    // Injected values (from an environment variable or a CLI flag) are written after the
    // transform, directly at the paths the caller named — so an injection targets the document's
    // current shape, not whatever shape a legacy document might have had before migrating.
    // Injected values are written before expansion, so an injected value containing `${env.X}` is
    // still expanded.
    let (injected, refused) = provenance::inject(&mut raw_instance, &options.injected);
    if !refused.is_empty() {
        return Err(ConfigError::InjectionRefused {
            errors: refused
                .into_iter()
                .map(|item| errors::InjectionRefusedError {
                    message: injection_refused_message(&item),
                })
                .collect(),
        });
    }
    // An injection is the more specific, more recent instruction for any path it shares with the
    // transform, so it must be layered on top rather than the other way around.
    let mut provenance_map = transform_provenance;
    provenance_map.merge(injected);

    if let Some(variables) = options.variables.as_deref()
        && let Err(mut err) = expansion::expand(
            &mut raw_instance,
            variables,
            Some(&location_data),
            // The merged map, so a failure inside a value a *transform* produced is attributed
            // to the transform for the same reason an injected one is attributed to its variable.
            &provenance_map,
        )
    {
        err.source_code = redaction.source_code();
        for kind in &mut err.errors {
            let span = match kind {
                ExpandErrorKind::NotPresent { span }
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

    let validator = match options.draft {
        Some(draft) => jsonschema::options()
            .with_draft(draft.to_jsonschema())
            .build(schema),
        None => jsonschema::validator_for(schema),
    }
    .map_err(invalid_schema)?;
    let schema_errors = validator.iter_errors(&raw_instance).collect::<Vec<_>>();
    if !schema_errors.is_empty() {
        // Schema validation runs on the untyped `raw_instance`, before any field has become a
        // `Redacted<T>`. `Redaction` is what stands in for it here: it finds the same secret
        // paths from the schema annotation `Redacted<T>`'s `JsonSchema` impl adds, so a secret
        // value is scrubbed from both the message and the document snippet even though no
        // `Redacted<T>` exists yet to do it itself.
        let errors = schema_errors
            .into_iter()
            .flat_map(|err| {
                if let Some(unexpected) = additional_properties_unexpected(&err)
                    && let Some(split) = split_additional_properties(
                        &err,
                        unexpected,
                        &provenance_map,
                        &location_data,
                        &redaction,
                    )
                {
                    return split;
                }
                let resolved = resolve_schema_error_span(&location_data, &err);
                let label = resolved.unwrap_or_else(empty_span);
                let provenance = resolve_provenance(&provenance_map, &err, label);
                if matches!(provenance, provenance::Provenance::Yaml { .. }) {
                    // Only these kinds' `jsonschema` message serializes the whole instance at the
                    // label's own, possibly-ancestor path -- an `Option<T>` field's `anyOf` wrapper
                    // embedding a secret nested inside it, or a container-level constraint printing
                    // the whole array or object it rejected. Everything else's message either names a
                    // field (`required`, `additionalProperties`) or quotes a scalar that's already at
                    // the label's own span, so only a label sitting inside a secret -- never one a
                    // secret merely sits inside -- needs scrubbing there.
                    let embeds_instance_subtree = matches!(
                        err.kind(),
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
                            // Not reachable while every schema is 2020-12, where `additionalItems`
                            // is not a keyword. Listed because it is the same shape as the others --
                            // its message prints the offending array elements at a label that is the
                            // array enclosing them -- and it becomes reachable as soon as a caller can
                            // supply a draft-07 schema, where a tuple is `items` plus `additionalItems`.
                            | ValidationErrorKind::AdditionalItems { .. }
                    );
                    // `resolved.is_none()` means the label never resolved to a real span at all, so
                    // `redaction.is_secret(label)` — which only checks spans `walk` actually
                    // recorded — has nothing to compare against and would wrongly say "not secret".
                    // Fall back to walking the schema along the error's own path directly.
                    let is_secret = if embeds_instance_subtree {
                        redaction.is_secret_or_encloses_one(label)
                    } else {
                        redaction.is_secret(label)
                    } || (resolved.is_none()
                        && is_secret_schema_path(schema, err.instance_path()));
                    let message = if is_secret {
                        format!("value failed schema validation ({})", err.kind().keyword())
                    } else {
                        err.to_string()
                    };
                    vec![Box::new(errors::ValidationError {
                        label: redaction.map_span(label),
                        message,
                    })
                        as Box<dyn Diagnostic + Send + Sync + 'static>]
                } else {
                    // A value written by injection or a transform never went through the document,
                    // so nothing has vetted its content the way writing it into a YAML file would.
                    // `.masked()` drops the raw value out of the message unconditionally, whether
                    // or not the schema separately marks the path secret — such a value is exactly
                    // as unvetted either way.
                    vec![Box::new(errors::InjectedValueError {
                        message: err.masked().to_string(),
                        provenance: provenance.to_string(),
                    })
                        as Box<dyn Diagnostic + Send + Sync + 'static>]
                }
            })
            .collect::<Vec<_>>();
        return Err(ConfigError::ValidationError(ValidationErrors {
            source_code: redaction.source_code(),
            errors,
        }));
    }

    // XXX(@goto-bus-stop): it would be nice to accumulate errors here, for example with https://docs.rs/serdev
    let instance: T = match serde_path_to_error::deserialize(&raw_instance) {
        Ok(instance) => instance,
        Err(err) => {
            // A type like `types::Url` or `types::Duration` fails here, at deserialization,
            // rather than at JSON-schema validation above — the schema only asserts `type:
            // string` for these. A value written by injection or a transform at this path still
            // needs its real source named, the same as a JSON-schema failure does.
            let pointer = provenance::pointer_of_error_path(err.path());
            let source = pointer
                .as_deref()
                .and_then(|pointer| provenance_map.lookup(pointer))
                .cloned();
            return Err(match source {
                Some(source) => {
                    // A `Deserialize` impl is free to embed the value verbatim in its error
                    // message — `regex::Error` does exactly this. Mask it out of the message the
                    // same way `.masked()` does for the JSON-schema-validation branch above.
                    let raw_value = pointer.as_deref().and_then(|p| raw_instance.pointer(p));
                    let inner = err.inner().to_string();
                    // Scalars count once the schema marks the field secret, for the reason
                    // `message_quotes_injected_secret` gives: an injected value has no span, so
                    // `Redaction::is_secret` has nothing to check and the schema is the only
                    // place left to ask.
                    let is_secret = provenance::location_of_error_path(err.path())
                        .is_some_and(|path| secrets::is_secret_schema_path(schema, &path));
                    let quotes_value = if is_secret {
                        message_quotes_injected_secret(&inner, raw_value)
                    } else {
                        message_quotes_injected_value(&inner, raw_value)
                    };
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
    instance.validate(ErrorCollector::new(
        &location_data,
        &provenance_map,
        &raw_instance,
        schema,
        &redaction,
        &mut errors,
    ));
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

    Ok(Parsed {
        value: instance,
        document: raw_instance,
        schema: schema.clone(),
        provenance: provenance_map,
    })
}

#[cfg(test)]
mod tests {
    use crate::Draft;
    use crate::ParseYamlOptions;
    use crate::YamlLocationData;
    use crate::configuration;
    use crate::message_quotes_injected_value;
    use crate::provenance::Injection;
    use jsonschema::paths::Location;
    use serde_json::json;

    /// Every variant maps to its `jsonschema` counterpart. A wrong arm here would silently
    /// validate a document against a different specification than the caller pinned, which no
    /// test asserting a successful parse would notice.
    #[test]
    fn every_draft_maps_to_its_jsonschema_counterpart() {
        for (ours, theirs) in [
            (Draft::Draft4, jsonschema::Draft::Draft4),
            (Draft::Draft6, jsonschema::Draft::Draft6),
            (Draft::Draft7, jsonschema::Draft::Draft7),
            (Draft::Draft201909, jsonschema::Draft::Draft201909),
            (Draft::Draft202012, jsonschema::Draft::Draft202012),
        ] {
            assert_eq!(ours.to_jsonschema(), theirs, "wrong mapping for {ours:?}");
        }
    }

    #[configuration]
    struct ApolloTelemetry {
        #[allow(unused)]
        endpoint: String,
        #[allow(unused)]
        other: Option<String>,
    }

    #[configuration]
    struct Telemetry {
        #[allow(unused)]
        apollo: ApolloTelemetry,
    }

    #[configuration]
    struct ProvenanceRoot {
        #[allow(unused)]
        telemetry: Telemetry,
    }

    /// A successful parse reports the paths an injection supplied -- the "which `${env.X}` line
    /// would make this override explicit in the document" question the map exists to answer.
    #[test]
    fn parse_with_provenance_reports_the_injected_paths_on_success() {
        let (config, provenance): (ProvenanceRoot, _) = ParseYamlOptions::default()
            .inject(vec![Injection::env(
                &["telemetry", "apollo", "endpoint"],
                json!("https://from-the-env/"),
                "APOLLO_USAGE_REPORTING_INGRESS_URL",
            )])
            .parse_with_provenance(
                r#"
telemetry:
  apollo:
    endpoint: https://from-the-file/
"#,
            )
            .expect("valid configuration");

        assert_eq!(config.telemetry.apollo.endpoint, "https://from-the-env/");
        assert!(!provenance.is_empty());
        assert_eq!(
            provenance.paths().collect::<Vec<_>>(),
            vec!["/telemetry/apollo/endpoint"]
        );
    }

    /// Overrides assembled from more than one source -- an environment variable and a command
    /// line flag, each with its own constructor -- all take effect. `inject` reads as additive,
    /// and discarding the earlier call would silently fall back to the document for those paths.
    #[test]
    fn inject_accumulates_across_calls() {
        let (_config, provenance): (ProvenanceRoot, _) = ParseYamlOptions::default()
            .inject(vec![Injection::env(
                &["telemetry", "apollo", "endpoint"],
                json!("https://from-the-env/"),
                "APOLLO_USAGE_REPORTING_INGRESS_URL",
            )])
            .inject(vec![Injection::cli_flag(
                &["telemetry", "apollo", "other"],
                json!("from-the-flag"),
                "--other",
            )])
            .parse_with_provenance("{}")
            .expect("valid configuration");

        assert_eq!(
            provenance.paths().collect::<Vec<_>>(),
            vec!["/telemetry/apollo/endpoint", "/telemetry/apollo/other"]
        );
    }

    /// A short injected value must not be substituted inside the message. Blind replacement of
    /// every occurrence turns `must be a well-formed name` into `must bvalue a wvaluell-formvalued
    /// namvalue` when the injected value is `e`.
    #[test]
    fn a_short_injected_value_does_not_shred_the_message() {
        let message = "must be a well-formed service name";
        assert!(message_quotes_injected_value(message, Some(&json!("e"))));
        assert!(message_quotes_injected_value(message, Some(&json!("se"))));
    }

    /// The word this crate itself uses as a stand-in is not exempt: a value that happens to equal
    /// it still has to be withheld, where a replace-with-itself pass silently let it through.
    #[test]
    fn an_injected_value_equal_to_the_placeholder_is_still_caught() {
        assert!(message_quotes_injected_value(
            "failed to parse value",
            Some(&json!("value"))
        ));
    }

    /// `Injection::env`/`cli_flag` take any JSON, so a secret can sit inside an injected object or
    /// array rather than at the top. Checking only a top-level string missed those.
    #[test]
    fn a_string_nested_in_an_injected_value_is_found() {
        let nested = json!({ "credentials": { "password": "hunter2" } });
        assert!(message_quotes_injected_value("got hunter2", Some(&nested)));

        let in_array = json!(["a-token-value"]);
        assert!(message_quotes_injected_value(
            "saw a-token-value",
            Some(&in_array)
        ));
    }

    /// A message that describes the problem without quoting the value is kept: that is the whole
    /// point of checking rather than always replacing.
    #[test]
    fn a_message_that_quotes_nothing_is_kept() {
        assert!(!message_quotes_injected_value(
            "must be a well-formed service name",
            Some(&json!("https://example.test/"))
        ));
        assert!(!message_quotes_injected_value("anything at all", None));
        // An empty string is contained in every message and gives nothing away.
        assert!(!message_quotes_injected_value("anything", Some(&json!(""))));
    }

    /// A parse with nothing injected comes back with an empty map.
    #[test]
    fn parse_with_provenance_is_empty_without_injections() {
        let (_config, provenance): (ProvenanceRoot, _) = ParseYamlOptions::default()
            .parse_with_provenance(
                r#"
telemetry:
  apollo:
    endpoint: https://from-the-file/
"#,
            )
            .expect("valid configuration");

        assert!(provenance.is_empty());
        assert_eq!(provenance.paths().count(), 0);
    }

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
}
