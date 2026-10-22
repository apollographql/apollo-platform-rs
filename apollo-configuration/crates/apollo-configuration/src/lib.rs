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
//! Build a [`ConfigParser`] to parse and validate YAML text into a [`Configuration`] struct.
//! Building compiles the schema once; reuse the parser for every document you parse.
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
//! Enable environment expansion by adding [`expansion::EnvVariables`] with
//! [`ConfigParserBuilder::add_variables`]. A parser performs no expansion by default.
//!
//! Enable `${file.PATH}` by adding [`expansion::FileVariables`] with
//! [`ConfigParserBuilder::add_variables`]. Files must contain UTF-8; one trailing LF or CRLF is
//! removed.
//!
//! It is an error to reference a variable that is not defined. The bash-style defaulting syntax
//! can be used to handle optional variables: `${env.VAR_NAME:-default}`.
//!
//! Write `$$` for a literal dollar sign while expansion is enabled. Without variable providers,
//! a parser leaves expansion syntax unchanged.
//!
//! A whole-value reference such as `port: ${env.PORT}` takes the type the schema declares at its
//! position:
//!
//! - An integer, number or boolean position converts the text: `8080` becomes a number, and
//!   `true`, `True` or `TRUE` a boolean. Integer and number positions also accept text such as
//!   `0042`, and numbers must be finite. Empty or `~` text is null where the position also
//!   admits null, as in `Option<u32>`; other text that does not spell the declared type
//!   produces an expansion error.
//! - A position declared as a string keeps the text, so `name: ${env.N}` with `N=42` gives `"42"`.
//! - Where the alternatives of a union or enum declare different types, the text stays. An
//!   alternative that cannot hold the value does not count, such as `null` in an `Option`, a
//!   constant the text is not, or an enum variant that does not have the field.
//! - A position the schema leaves unconstrained, such as a `serde_json::Value` field, takes the
//!   text's plain YAML reading: `8080` becomes a number, `true` a boolean, and `~` or empty text
//!   null. Where only an object alternative leaves it unconstrained, as in a string-or-map union,
//!   the text stays.
//!
//! Partial substitutions such as `count-${env.N}` stay strings.
//!
//! The declared type is found through references too: `$ref`, and `$dynamicRef` in draft
//! 2020-12 or `$recursiveRef` in draft 2019-09 schemas.
//!
//! ```rust
//! use apollo_configuration::configuration;
//! use apollo_configuration::ConfigParser;
//! use apollo_configuration::expansion::MapVariables;
//! use std::collections::HashMap;
//!
//! #[configuration]
//! struct Config {
//!     concurrency: usize,
//! }
//!
//! let variables = MapVariables(HashMap::from([("MAX_CONCURRENCY".into(), "512".into())]));
//! let parser = ConfigParser::<Config>::builder()
//!     .add_variables(variables)
//!     .build()
//!     .unwrap();
//! let config = parser.parse_yaml("concurrency: ${env.MAX_CONCURRENCY}").unwrap();
//! assert_eq!(config.concurrency, 512);
//! ```
//!
//! If your configuration structure contains secrets, API keys, passwords, or sensitive URLs,
//! remember to use a redaction helper such as [`apollo-redaction`].
//!
//! [`apollo-redaction`]: https://docs.rs/apollo-redaction
//!
//! # Values from outside the document
//!
//! Use [`ConfigParserBuilder::inject`] to supply configuration values from environment variables
//! or command-line flags. See [`provenance`] for an example.
//!
//! # Overriding the generated schema
//!
//! See [`ConfigParserBuilder::schema`] for custom schemas and [`ConfigParserBuilder::draft`] for
//! selecting a JSON Schema draft.
//!
//! # Types for use as configuration values
//!
//! Primitive Rust types and several ecosystem types are supported as configuration values.
//! The [`types`] module provides wrappers for common external types that can be
//! used in configuration.
//!
//! Available newtypes:
//! - [`types::Duration`] - human-readable format (`30s`, `5m`, `1h30m`, `100ms`)
//! - [`types::ByteSize`] - human-readable format (`1KB`, `20 GiB`)
//! - [`types::IpAddr`], [`types::Ipv4Addr`], [`types::Ipv6Addr`]
//! - [`types::SocketAddr`], [`types::SocketAddrV4`], [`types::SocketAddrV6`]
//! - [`types::Url`]
//! - [`types::Method`], [`types::Uri`], [`types::HeaderName`], [`types::HeaderValue`],
//!   [`types::HeaderMap`]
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
//! let parser = apollo_configuration::ConfigParser::<ApiConfig>::builder()
//!     .build()
//!     .unwrap();
//! let config = parser.parse_yaml("api_key: secret-key-123").unwrap();
//!
//! // The value is accessible but protected from accidental logging
//! assert_eq!(config.api_key.unredact(), "secret-key-123");
//! assert_eq!(config.api_key.to_string(), "[REDACTED]");
//! ```
//!
//! See the [`apollo-redaction`] crate for details.
//!
//! A secret supplied through a YAML alias is also redacted at its anchor. Public fields
//! beside a secret inside an anchored object remain visible in diagnostic snippets.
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
//! use apollo_configuration::ConfigParser;
//! use apollo_configuration::configuration;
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
//! let parser = ConfigParser::<Config>::builder().build().unwrap();
//!
//! let config = parser.parse_yaml(r#"log_level: debug"#).unwrap();
//! assert_eq!(config.log_level, LogLevel::Debug);
//!
//! let config = parser.parse_yaml(r#"{}"#).unwrap();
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
//! let parser = apollo_configuration::ConfigParser::<DemandControlConfig>::builder()
//!     .build()
//!     .unwrap();
//! let config = parser.parse_yaml(r#"
//!     enabled: true
//!     mode: measure
//! "#).unwrap();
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
use saphyr::YamlDataOwned;
use schemars::JsonSchema;
use schemars::SchemaGenerator;
use serde::Deserialize;

mod errors;
pub mod expansion;
mod overridable;
mod parser;
#[doc(hidden)]
pub mod private;
pub mod provenance;
mod schema_ref;
mod secrets;
pub mod types;
mod validate;
mod yaml_aliases;

use secrets::Redaction;

pub use apollo_configuration_macros::configuration;
pub use errors::*;
pub use overridable::Overridable;
pub use parser::ConfigParser;
pub use parser::ConfigParserBuilder;
pub use validate::ErrorCollector;
pub use validate::Validate;
pub use validate::validate;

/// JSON Schema version to use with [`ConfigParserBuilder::draft`].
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

/// Lets consumers that are generic over [`Configuration`] accept "no settings".
impl Configuration for () {}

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

/// Returns `None` for NaN and infinities, which JSON cannot represent.
fn yaml_number_to_json(number: &yaml_serde::Number) -> Option<serde_json::Number> {
    if let Some(integer) = number.as_i64() {
        Some(integer.into())
    } else if let Some(integer) = number.as_u64() {
        Some(integer.into())
    } else {
        number.as_f64().and_then(serde_json::Number::from_f64)
    }
}

// We have to do multiple things with our YAML values.
// 1. Validate according to JSON Schema: this requires a dynamic `serde_json::Value`.
// 2. Report errors with source location. This requires a parse tree with location data
// 2. Parse into a Rust struct with source locations. This requires serde + a parse tree with
//    location data
fn yaml_to_json<'a, 'b>(
    location_data: &YamlLocationData,
    location: LazyLocation<'a, 'b>,
    yaml: yaml_serde::Value,
) -> Result<serde_json::Value, YamlToJsonError> {
    let source_code = location_data.source_code.clone();
    let make_span = || {
        location_data
            .resolve_instance_span(&(&location).into())
            .unwrap_or_else(empty_span)
    };

    Ok(match yaml {
        yaml_serde::Value::Null => serde_json::Value::Null,
        yaml_serde::Value::Bool(value) => serde_json::Value::Bool(value),
        yaml_serde::Value::Number(value) => {
            serde_json::Value::Number(yaml_number_to_json(&value).ok_or_else(|| {
                YamlToJsonError::InvalidNumberError {
                    source_code: source_code.clone(),
                    label: make_span(),
                }
            })?)
        }
        yaml_serde::Value::String(value) => serde_json::Value::String(value),
        yaml_serde::Value::Tagged(tagged) => yaml_to_json(location_data, location, tagged.value)?,
        yaml_serde::Value::Mapping(value) => serde_json::Value::Object(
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
        yaml_serde::Value::Sequence(value) => serde_json::Value::Array(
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
    aliases: Vec<yaml_aliases::Alias>,
    /// The byte offset of each character, for a document that is not all ASCII.
    ///
    /// `saphyr` counts its markers in characters, not bytes -- its `Marker::index` docstring says
    /// "in bytes" but the field it returns is declared "The index (in chars)", and the scanner
    /// advances it once per `char`. Every offset this crate uses is a byte offset, so the two have
    /// to be reconciled somewhere. For an all-ASCII document the two are equal and this stays
    /// `None`, which is the common case and costs nothing.
    ///
    /// Entry `i` is the offset of the `i`th character `saphyr` read, so a leading byte order mark,
    /// which it does not read, has no entry.
    char_offsets: Option<Vec<usize>>,
    /// Whether every value in the text has a recorded position. `saphyr` keeps no document for a
    /// mapping that repeats a key, and only the first of several documents is recorded.
    complete: bool,
}

impl YamlLocationData {
    fn parse(text: &str) -> Result<Self, errors::ConfigError> {
        // `yaml_serde` skips a leading byte order mark, but `saphyr` would read it as part of the
        // first key, which then matches no field and is never found to be secret.
        let body = text.strip_prefix('\u{feff}').unwrap_or(text);
        let skipped_chars = usize::from(body.len() < text.len());
        let mut location_data = Self {
            source_code: Arc::from(text),
            char_offsets: (!text.is_ascii()).then(|| {
                text.char_indices()
                    .skip(skipped_chars)
                    .map(|(offset, _)| offset)
                    .collect()
            }),
            ..Self::empty()
        };
        let (loaded, aliases) = yaml_aliases::load(body).map_err(|error| {
            let offset = location_data.byte_offset(error.marker().index());
            errors::YamlReadError::from_saphyr(error, offset)
        })?;

        location_data.complete = loaded.len() == 1;
        match loaded.into_iter().next() {
            None => Ok(Self::empty()),
            Some(marked_yaml) => Ok(Self {
                marked_yaml,
                aliases,
                ..location_data
            }),
        }
    }

    fn empty() -> Self {
        Self {
            source_code: Arc::from(""),
            marked_yaml: MarkedYamlOwned::from_bare_yaml(saphyr::Yaml::BadValue),
            aliases: Vec::new(),
            char_offsets: None,
            complete: false,
        }
    }

    /// Whether the positions of every value in the text are known, so its secrets can be hidden.
    fn has_positions(&self) -> bool {
        self.complete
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

    /// The span of the first node, in document order, that starts at or after byte `offset`.
    fn first_node_from(&self, offset: usize) -> Option<SourceSpan> {
        fn find(
            location_data: &YamlLocationData,
            node: &MarkedYamlOwned,
            offset: usize,
        ) -> Option<SourceSpan> {
            let span = location_data.to_miette_span(node.span);
            if span.offset() >= offset {
                return Some(span);
            }
            if span.offset() + span.len() < offset {
                return None;
            }
            match &node.data {
                YamlDataOwned::Mapping(mapping) => mapping
                    .iter()
                    .flat_map(|(key, value)| [key, value])
                    .find_map(|child| find(location_data, child, offset)),
                YamlDataOwned::Sequence(sequence) => sequence
                    .iter()
                    .find_map(|child| find(location_data, child, offset)),
                YamlDataOwned::Tagged(_, child) => find(location_data, child, offset),
                _ => None,
            }
        }
        find(self, &self.marked_yaml, offset)
    }

    fn resolve_error_path(&self, path: &serde_path_to_error::Path) -> Option<miette::SourceSpan> {
        let location = provenance::location_of_error_path(path)?;
        self.resolve_instance_span(&location)
    }
}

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
    location_data: &YamlLocationData,
    redaction: &Redaction,
) -> Option<Vec<Box<dyn Diagnostic + Send + Sync + 'static>>> {
    if injected.is_empty() {
        return None;
    }
    let sources: Vec<Option<&'p provenance::Provenance>> = unexpected
        .iter()
        .map(|name| injected.lookup(&key_pointer(err, name)))
        .collect();

    let first = *sources.first()?;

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
                    None => Box::new(document_validation_error(
                        err,
                        &err.instance_path().join(name.as_str()),
                        redaction,
                        location_data.resolve_key_span(err.instance_path(), name),
                        message,
                    )) as Box<dyn Diagnostic + Send + Sync + 'static>,
                }
            })
            .collect(),
    )
}

fn key_pointer(err: &jsonschema::ValidationError<'_>, name: &str) -> String {
    err.instance_path().join(name).to_string()
}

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
            // Draft-07: the message includes the rejected array elements.
            | ValidationErrorKind::AdditionalItems { .. }
            | ValidationErrorKind::UnevaluatedItems { .. }
    )
}

/// Label a document value and mask messages that could contain secrets.
///
/// For a split `AdditionalProperties` error, pass the unexpected key's instance path and span.
fn document_validation_error(
    err: &jsonschema::ValidationError<'_>,
    path: &Location,
    redaction: &Redaction,
    resolved: Option<SourceSpan>,
    message: String,
) -> errors::ValidationError {
    let label = resolved.unwrap_or_else(empty_span);
    // Without a YAML span, only the schema can identify a secret.
    let is_secret = if schema_error_embeds_subtree(err.kind()) {
        redaction.is_secret_or_encloses_one(label)
    } else {
        redaction.is_secret(label)
    } || (resolved.is_none() && redaction.is_secret_schema_path(path));
    errors::ValidationError {
        label: redaction.map_span(label),
        message: if is_secret {
            format!("value failed schema validation ({})", err.kind().keyword())
        } else {
            message
        },
    }
}

fn instance_value<'a>(
    instance: &'a serde_json::Value,
    path: &Location,
) -> Option<&'a serde_json::Value> {
    instance.pointer(path.as_str())
}

// Some masked errors, including custom keyword errors, still contain instance text.
fn withheld_injected_schema_message(
    err: &jsonschema::ValidationError<'_>,
    redaction: &Redaction,
    raw_value: Option<&serde_json::Value>,
) -> String {
    let message = err.masked().to_string();
    if secrets::injected_message_quotes_value(redaction, err.instance_path(), &message, raw_value) {
        format!("value failed schema validation ({})", err.kind().keyword())
    } else {
        message
    }
}

#[cfg(test)]
mod tests {
    use crate::Draft;
    use crate::YamlLocationData;
    use jsonschema::paths::Location;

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

    #[test]
    fn integers_above_i64_max_keep_their_precision() {
        let number: yaml_serde::Number = yaml_serde::from_str("18446744073709551615").unwrap();
        assert_eq!(crate::yaml_number_to_json(&number), Some(u64::MAX.into()));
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

    #[test]
    fn a_custom_schema_message_that_quotes_the_instance_is_withheld() {
        let secret = serde_json::json!("super-secret-value");
        let err = jsonschema::ValidationError::custom(format!("got {secret}"));
        let redaction =
            crate::secrets::Redaction::compute(&YamlLocationData::empty(), &serde_json::json!({}));
        let message = super::withheld_injected_schema_message(&err, &redaction, Some(&secret));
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
