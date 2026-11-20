use std::marker::PhantomData;
use std::sync::Arc;

use jsonschema::paths::LazyLocation;
use jsonschema::paths::Location;
use miette::Diagnostic;
use serde_json::Value;

use crate::Configuration;
use crate::Draft;
use crate::ErrorCollector;
use crate::YamlLocationData;
use crate::YamlToJsonError;
use crate::additional_properties_unexpected;
use crate::document_validation_error;
use crate::errors;
use crate::errors::ConfigError;
use crate::errors::ExpandErrorKind;
use crate::errors::InvalidSchemaError;
use crate::errors::ValidationErrors;
use crate::expansion;
use crate::export_json_schema;
use crate::instance_value;
use crate::provenance;
use crate::resolve_provenance;
use crate::resolve_schema_error_span;
use crate::schema_error_embeds_subtree;
use crate::schema_ref;
use crate::schema_ref::SchemaIndex;
use crate::secrets;
use crate::secrets::Redaction;
use crate::split_additional_properties;
use crate::validate;
use crate::withheld_injected_schema_message;
use crate::yaml_to_json;

/// Parses YAML documents into a [`Configuration`] type `T`.
///
/// Create one with [`ConfigParser::builder`] and keep it for as long as you parse documents
/// against the same settings: building compiles the schema, and parsing reuses it. A parser can
/// be shared between threads.
///
/// # Example
///
/// ```rust
/// use apollo_configuration::ConfigParser;
/// use apollo_configuration::configuration;
///
/// #[configuration]
/// struct Config {
///     concurrency: usize,
/// }
///
/// let parser = ConfigParser::<Config>::builder().build()?;
/// for text in ["concurrency: 1", "concurrency: 2"] {
///     let _config = parser.parse_yaml(text)?;
/// }
/// # Ok::<(), apollo_configuration::ConfigError>(())
/// ```
pub struct ConfigParser<T> {
    schema: Arc<SchemaIndex>,
    validator: jsonschema::Validator,
    variables: Vec<Box<dyn expansion::VariableProvider>>,
    injected: Vec<provenance::Injection>,
    config: PhantomData<fn() -> T>,
}

impl<T> std::fmt::Debug for ConfigParser<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConfigParser").finish_non_exhaustive()
    }
}

/// Settings for a [`ConfigParser`], created by [`ConfigParser::builder`].
///
/// A parser built with no settings validates against the schema [`export_json_schema`] generates
/// for `T` and leaves expansion syntax unchanged.
pub struct ConfigParserBuilder<T> {
    variables: Vec<Box<dyn expansion::VariableProvider>>,
    injected: Vec<provenance::Injection>,
    schema: Option<Value>,
    draft: Option<Draft>,
    config: PhantomData<fn() -> T>,
}

impl<T: Configuration> ConfigParserBuilder<T> {
    /// Append a provider after the existing providers. The first to recognize the kind handles
    /// the reference, including missing-value errors and fallbacks.
    ///
    /// A parser has no providers by default. Add [`EnvVariables`](expansion::EnvVariables)
    /// to enable environment expansion.
    pub fn add_variables(mut self, provider: impl expansion::VariableProvider + 'static) -> Self {
        self.variables.push(Box::new(provider));
        self
    }

    /// Override configuration values with values supplied by environment variables or CLI flags.
    ///
    /// Read each variable or flag in the caller and pass its value as a [`provenance::Injection`].
    /// `${env.X}` references within injected values expand when a variable provider is configured.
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
    /// [`ConfigParser::parse_yaml`] returns [`ConfigError::InjectionRefused`] for an empty
    /// path, a non-object ancestor, a populated object at the target path, or injections with
    /// duplicate or overlapping paths.
    pub fn inject(mut self, injected: impl IntoIterator<Item = provenance::Injection>) -> Self {
        self.injected.extend(injected);
        self
    }

    /// Validate against this schema instead of the one [`export_json_schema`] generates for `T`.
    ///
    /// Call `export_json_schema::<T>()`, edit the result, and pass it here. For example, add
    /// `additionalProperties: false` to reject unknown fields on a type using `#[serde(flatten)]`.
    ///
    /// The supplied schema must include redaction metadata for all secret fields. Preserve the
    /// `x-apollo-secret: true` annotations that [`apollo_redaction::Redacted`] adds to the
    /// generated schema. Missing annotations can expose secret values in error messages and
    /// YAML snippets, even when the corresponding fields in `T` use `Redacted`. If the schema can
    /// reach a secret through a keyword such as `not` or `propertyNames`, diagnostics hide the
    /// whole value that keyword applies to, or the whole document when that is the root.
    ///
    /// Values must still deserialize into `T` and pass its [`Validate`](crate::Validate)
    /// implementation.
    pub fn schema(mut self, schema: Value) -> Self {
        self.schema = Some(schema);
        self
    }

    /// Select the JSON Schema draft, overriding the schema's `$schema` declaration.
    ///
    /// By default, the draft comes from `$schema`, or defaults to draft 2020-12 when absent.
    pub fn draft(mut self, draft: Draft) -> Self {
        self.draft = Some(draft);
        self
    }

    /// Compile the schema and create the parser.
    ///
    /// # Errors
    /// Returns [`ConfigError::InvalidSchema`] if the schema is invalid under the selected draft,
    /// has a reference that does not resolve, or a validator cannot be built from it.
    pub fn build(self) -> Result<ConfigParser<T>, ConfigError> {
        let schema = self.schema.unwrap_or_else(export_json_schema::<T>);
        let draft = self
            .draft
            .map_or_else(
                || schema_ref::detect_draft(&schema),
                |draft| Ok(draft.to_jsonschema()),
            )
            .map_err(unresolved_reference)?;
        let index = SchemaIndex::new(&schema, draft).map_err(unresolved_reference)?;
        let validator = jsonschema::options()
            .with_registry(index.registry())
            .with_base_uri(schema_ref::BASE_URI)
            .with_draft(draft)
            .build(&schema)
            .map_err(invalid_schema)?;
        Ok(ConfigParser {
            schema: Arc::new(index),
            validator,
            variables: self.variables,
            injected: self.injected,
            config: PhantomData,
        })
    }
}

fn invalid_schema(err: impl ToString) -> ConfigError {
    ConfigError::InvalidSchema(InvalidSchemaError {
        message: err.to_string(),
    })
}

/// Restates a failure to register the schema in terms of the `$ref` the user wrote.
fn unresolved_reference(err: schema_ref::BuildError) -> ConfigError {
    match err {
        schema_ref::BuildError::Registry(referencing::Error::Unretrievable { uri, .. }) => {
            invalid_schema(format_args!(
                "the reference '{uri}' does not resolve in the supplied schema under the selected draft"
            ))
        }
        other => invalid_schema(other),
    }
}

impl<T: Configuration> ConfigParser<T> {
    /// Start configuring a parser for `T`.
    pub fn builder() -> ConfigParserBuilder<T> {
        ConfigParserBuilder {
            variables: Vec::new(),
            injected: Vec::new(),
            schema: None,
            draft: None,
            config: PhantomData,
        }
    }

    /// Parse and validate `text` into `T`.
    ///
    /// # Errors
    /// Returns a [`ConfigError`] describing why the document is not a valid `T`.
    pub fn parse_yaml(&self, text: &str) -> Result<T, ConfigError> {
        let location_data = YamlLocationData::parse(text)?;
        let redaction = Redaction::lazy(&location_data, Arc::clone(&self.schema));

        let instance = yaml_serde::from_str(text).map_err(|error| {
            // Without positions no secret can be found, so any copy would show them all.
            let redaction = location_data.has_positions().then(|| &*redaction);
            errors::YamlReadError::from_yaml_serde(
                error,
                text,
                &location_data,
                redaction,
                self.schema.marks_secrets(),
            )
        })?;
        let mut raw_instance: serde_json::Value = if matches!(instance, yaml_serde::Value::Null) {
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

        // Inject first so references inside overrides expand too.
        let (injected, refused) = provenance::inject(&mut raw_instance, &self.injected);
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

        if !self.variables.is_empty()
            && let Err(mut err) = expansion::expand(
                &mut raw_instance,
                &self.variables,
                Some(&location_data),
                &self.validator,
                &injected,
            )
        {
            err.source_code = redaction.source_code();
            for kind in &mut err.errors {
                let span = match kind {
                    ExpandErrorKind::NotPresent { span, .. }
                    | ExpandErrorKind::InvalidExpansion { span }
                    | ExpandErrorKind::NotUnicode { span }
                    | ExpandErrorKind::UnprefixedExpansion { span, .. }
                    | ExpandErrorKind::NotANumber { span, .. }
                    | ExpandErrorKind::NotABoolean { span }
                    | ExpandErrorKind::Unreadable { span, .. } => span,
                    // Attributed to an injection instead of a document location, so there is no
                    // span to carry over to the redacted copy.
                    ExpandErrorKind::InjectedNotPresent { .. }
                    | ExpandErrorKind::InjectedInvalid { .. }
                    | ExpandErrorKind::InjectedUnreadable { .. } => continue,
                };
                *span = redaction.map_span(*span);
            }
            return Err(err.into());
        }

        let schema_errors = self
            .validator
            .iter_errors(&raw_instance)
            .collect::<Vec<_>>();
        if !schema_errors.is_empty() {
            // Values are not yet wrapped in Redacted<T>; mask schema errors and YAML snippets here.
            let mut errors: Vec<Box<dyn Diagnostic + Send + Sync + 'static>> = Vec::new();
            for err in schema_errors {
                if let Some(unexpected) = additional_properties_unexpected(&err)
                    && let Some(split) = split_additional_properties(
                        &err,
                        unexpected,
                        &injected,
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
                                &redaction,
                                instance_value(&raw_instance, err.instance_path()),
                            )
                        };
                        let diagnostic = document_validation_error(
                            &err,
                            err.instance_path(),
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
                    Some(source) => errors.push(Box::new(errors::InjectedValueError {
                        message: withheld_injected_schema_message(
                            &err,
                            &redaction,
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
                let location = provenance::location_of_error_path(err.path());
                let pointer = location.as_ref().map(Location::to_string);
                let source = pointer
                    .as_deref()
                    .and_then(|pointer| injected.lookup(pointer))
                    .cloned();
                return Err(match source {
                    Some(source) => {
                        let raw_value = pointer.as_deref().and_then(|p| raw_instance.pointer(p));
                        let inner = err.inner().to_string();
                        let quotes_value = location.as_ref().is_some_and(|location| {
                            secrets::injected_message_quotes_value(
                                &redaction, location, &inner, raw_value,
                            )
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
                        // Redacted<T> masks its error message, but the YAML snippet also needs
                        // redaction.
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
            redaction: &redaction,
        };
        instance.validate(ErrorCollector::new(&context, &mut errors));
        if !errors.is_empty() {
            // Collector labels already refer to the redacted document.
            return Err(ConfigError::ValidationError(ValidationErrors {
                source_code: redaction.source_code(),
                errors,
            }));
        }

        Ok(instance)
    }
}
