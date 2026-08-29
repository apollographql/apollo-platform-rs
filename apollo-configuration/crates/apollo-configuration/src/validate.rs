//! Implementation for custom validation rules in configuration.

use apollo_redaction::Redacted;

use crate::ValidationErrors;
use crate::YamlLocationData;
use crate::errors::InjectedDiagnostic;
use crate::errors::InjectedValueError;
use crate::errors::ValidationError;
use crate::provenance::Provenance;
use crate::provenance::ProvenanceMap;
use crate::secrets::Redaction;
use crate::secrets::strip_matching_quotes;
use jsonschema::paths::Location;
use jsonschema::paths::LocationSegment;
use miette::Diagnostic;
use serde_json::Value;
use std::fmt::Display;
use std::sync::Arc;

/// Error collector for custom validation rules.
///
/// When implementing your own validation rule for an object or list of elements, use the
/// [`ErrorCollector::nest`] method to track the current location for error reporting.
// XXX(@goto-bus-stop): an alternative API could not use the `.nest(property)` style, but have
// several methods that take JSON pointers:
//  - `report_at(JSONPointer, Diagnostic)` (and `report(Diagnostic)`)
//  - `span_at(JSONPointer)` (and `span()`)
//  - `at(JSONPointer)`
// This may be nicer to use, but I think we can start with this more minimal, more manual approach.
pub struct ErrorCollector<'e> {
    location_data: &'e YamlLocationData,
    provenance_map: &'e ProvenanceMap,
    json_instance: &'e Value,
    /// The generated schema, for the secret check an injected value cannot make from a span.
    schema: &'e Value,
    redaction: &'e Redaction,
    errors: &'e mut Vec<Box<dyn Diagnostic + Send + Sync + 'static>>,
    path: Location,
}

impl<'e> ErrorCollector<'e> {
    pub(crate) fn new(
        location_data: &'e YamlLocationData,
        provenance_map: &'e ProvenanceMap,
        json_instance: &'e Value,
        schema: &'e Value,
        redaction: &'e Redaction,
        errors: &'e mut Vec<Box<dyn Diagnostic + Send + Sync + 'static>>,
    ) -> Self {
        Self {
            location_data,
            provenance_map,
            json_instance,
            schema,
            redaction,
            errors,
            path: Location::new(),
        }
    }

    /// Produce a validator for an "inner" type. This means a type that's nested in Rust-land, but
    /// not in the source YAML.
    pub fn inner(&mut self) -> ErrorCollector<'_> {
        ErrorCollector {
            location_data: self.location_data,
            provenance_map: self.provenance_map,
            json_instance: self.json_instance,
            schema: self.schema,
            redaction: self.redaction,
            errors: self.errors,
            path: self.path.clone(),
        }
    }

    /// Produce a validator for a nested object property or array index.
    pub fn nest<'s, 'a>(
        &'s mut self,
        segment: impl Into<LocationSegment<'a>>,
    ) -> ErrorCollector<'s> {
        ErrorCollector {
            location_data: self.location_data,
            provenance_map: self.provenance_map,
            json_instance: self.json_instance,
            schema: self.schema,
            redaction: self.redaction,
            errors: self.errors,
            path: self.path.join(segment),
        }
    }

    /// The current location's span in the original document, or `None` when the location has no
    /// place in the document — an injected value never appeared there.
    fn raw_span_opt(&self) -> Option<miette::SourceSpan> {
        self.location_data.resolve_instance_span(&self.path)
    }

    /// [`Self::raw_span_opt`], collapsing "not in the document" to an empty span, for the internal
    /// callers that need one either way.
    fn raw_span(&self) -> miette::SourceSpan {
        self.raw_span_opt()
            .unwrap_or_else(|| miette::SourceSpan::new(0.into(), 0))
    }

    /// The document text `span` covers, exactly as written.
    fn raw_text(&self, span: miette::SourceSpan) -> &str {
        &self.location_data.source_code[span.offset()..span.offset() + span.len()]
    }

    /// The current location's value in `json_instance`, navigating `self.path` one segment at a
    /// time. `json_instance` is the document after environment-variable expansion, so this is
    /// where a `${env.NAME}` reference's resolved value lives — `self.raw_text` only ever sees
    /// the unexpanded `${env.NAME}` text.
    fn json_value(&self) -> Option<&Value> {
        let mut value = self.json_instance;
        for segment in self.path.iter() {
            value = match segment {
                LocationSegment::Property(name) => value.get(name.as_ref())?,
                LocationSegment::Index(index) => value.get(index)?,
            };
        }
        Some(value)
    }

    /// The current location's span in the document, resolved against the document the resulting
    /// diagnostic carries. Use it to build a diagnostic of your own and hand it to
    /// [`Self::report`].
    ///
    /// `None` when the value *in effect* did not come from the document --
    /// [`crate::ParseYamlOptions::inject`] supplied it from an environment variable or a flag, or
    /// [`crate::ParseYamlOptions::transform`] wrote it while reshaping the document. That includes
    /// a path the document does have a line for but an injection overrode: the line is still
    /// there, and labelling it would point at a value no longer in effect.
    ///
    /// Give the label `None` too: `#[label]` on an `Option<SourceSpan>` renders no label at all,
    /// and [`Self::report`] names the source that supplied the value instead.
    pub fn span(&self) -> Option<miette::SourceSpan> {
        // A document span exists for a path an injection *overrode* as well as for one it left
        // alone, and pointing at it would blame the operator for text that is no longer in
        // effect. Provenance decides, not the presence of a span.
        match self.provenance() {
            Provenance::Yaml { .. } => Some(self.redaction.map_span(self.raw_span_opt()?)),
            _ => None,
        }
    }

    /// Where the value at the current location came from: the document, or an injection or
    /// transform recorded before parsing (see [`crate::ParseYamlOptions::inject`] and
    /// [`crate::ParseYamlOptions::transform`]).
    fn provenance(&self) -> Provenance {
        self.provenance_map
            .resolve(&self.path.to_string(), || self.raw_span())
    }

    /// Report a validation error at the current location.
    ///
    /// Any [`miette::Diagnostic`] can be used as the error value, but the recommendation for
    /// Apollo products is to use [`apollo_errors`], for its error code support.
    ///
    /// The diagnostic's message is reported as the caller wrote it. Unlike
    /// [`Self::report_simple`], nothing here inspects it for a secret value, so a message built
    /// from `unredact()` is printed in full -- see the note on secrets in [`Validate`].
    ///
    /// When the value at the current location was injected by
    /// [`crate::ParseYamlOptions::inject`] rather than read from the document, the diagnostic is
    /// reported with the environment variable or flag that set it attached. The diagnostic itself
    /// is untouched -- its message, its code, anything it labels -- so this costs the caller
    /// nothing and applies however they chose to report.
    pub fn report(&mut self, diag: impl Diagnostic + Send + Sync + 'static) {
        match self.provenance() {
            Provenance::Yaml { .. } => self.errors.push(Box::new(diag)),
            source => self.errors.push(Box::new(InjectedDiagnostic {
                inner: Box::new(diag),
                provenance: source.to_string(),
            })),
        }
    }

    /// Report a validation error at the current location. This is intended for one-off, simple,
    /// single-field errors pointing at the current value.
    ///
    /// When the value came from the document, the error labels its span, redacted the same way as
    /// [`Self::span`] when the schema marks that path secret. When it was written by
    /// [`crate::ParseYamlOptions::inject`] or [`crate::ParseYamlOptions::transform`] instead, the
    /// error names the environment variable, CLI flag, or transform that set it, since there is no
    /// document span to label; the current value's own text is also scrubbed out of `message` in
    /// that case — the same masking a JSON-schema or deserialize error gets — even if you
    /// formatted the value into `message` yourself. Such a value is masked this way regardless of
    /// whether the schema separately marks its path secret: it never went through the document, so
    /// nothing has vetted its content either way.
    ///
    /// We generally recommend you use [`apollo_errors`] for errors, even configuration validation
    /// errors, for example for its error codes.
    pub fn report_simple(&mut self, message: impl Display) {
        match self.provenance() {
            Provenance::Yaml { span: raw_span } => {
                let message = message.to_string();
                // A `Validate` impl that formats a `Redacted<T>` field's own decoded value into
                // its message (`format!("{value} is not allowed", value = field.unredact())`) is
                // the one way a secret can still reach a diagnostic after `Redacted<T>`'s own
                // scrubbing withholds it from the deserialization error `parse_yaml` produces
                // instead. Only replace the message when it actually contains that value: a
                // validator is free to describe *something about* a secret field (its scheme, its
                // length) without quoting the field itself, and that description isn't what this
                // is guarding against.
                let message = if self.redaction.is_secret(raw_span)
                    && self.message_quotes_secret(raw_span, &message)
                {
                    "value failed custom validation".to_string()
                } else {
                    message
                };
                self.report(ValidationError {
                    label: self.redaction.map_span(raw_span),
                    message,
                })
            }
            source => {
                let raw_value = self.json_instance.pointer(&self.path.to_string());
                let message = message.to_string();
                // An injected value has no span, so `Redaction::is_secret` has nothing to check
                // and the schema is the only place left to ask whether this field holds a secret.
                // Without that question a `Redacted<u64>` an injection supplied is masked less
                // than the same field written in the document, which inverts the guarantee.
                let quotes_value = if crate::secrets::is_secret_schema_path(self.schema, &self.path)
                {
                    crate::message_quotes_injected_secret(&message, raw_value)
                } else {
                    crate::message_quotes_injected_value(&message, raw_value)
                };
                let message = if quotes_value {
                    "value failed custom validation".to_string()
                } else {
                    message
                };
                // Pushed rather than reported: `InjectedValueError` already carries the
                // provenance as its own `#[help]`, and `report` would wrap it again for the same
                // reason, rendering the message and the help twice each.
                self.errors.push(Box::new(InjectedValueError {
                    message,
                    provenance: source.to_string(),
                }));
            }
        }
    }

    /// Whether `message` quotes the value at `raw_span`. Checked two ways: against the document
    /// text exactly as written (a quoted scalar's surrounding quotes stripped first, since
    /// `field.unredact()` yields the decoded value with no quotes, but the span still covers the
    /// quoted YAML source), and against the same value after environment-variable expansion. The
    /// second check is what catches a `${env.NAME}` reference: `field.unredact()` yields the
    /// expanded value, which never appears in the raw document text expansion runs before.
    ///
    /// An empty candidate never counts. A key written with no value -- inside a secret struct, so
    /// still at a secret span -- yields `""`, and every message contains the empty string, so the
    /// check would replace messages that quote nothing at all. Nothing is being protected there
    /// either: a value that was never written cannot leak. A short value is a different matter and
    /// still counts, because a one-character secret in a message is a one-character secret in a
    /// message; that direction errs toward scrubbing, which is the safe way to be wrong here.
    fn message_quotes_secret(&self, raw_span: miette::SourceSpan, message: &str) -> bool {
        let quoted = |candidate: &str| !candidate.is_empty() && message.contains(candidate);

        quoted(strip_matching_quotes(self.raw_text(raw_span)))
            || self
                .json_value()
                .and_then(json_scalar_as_text)
                .is_some_and(|expanded| quoted(&expanded))
    }

    /// Returns the number of errors already reported.
    ///
    /// This concerns *all* errors, not just errors generated in the current call to
    /// [`Validate::validate`] or its descendents. For example, when validating the second item in
    /// a list, `.len()` will include validation errors from the first item in the list.
    pub fn len(&self) -> usize {
        self.errors.len()
    }

    /// Returns true if any errors have been reported.
    pub fn is_empty(&self) -> bool {
        self.errors.is_empty()
    }
}

/// `value` as the text a `Display` impl would render it as, for the JSON scalar types
/// `unredact()` can plausibly return: a string as itself, a number or bool as its literal.
/// `None` for `Null`, an object, or an array — types [`ErrorCollector::message_quotes_secret`]
/// has no comparable rendering for.
fn json_scalar_as_text(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(value) => Some(value.to_string()),
        Value::Null | Value::Object(_) | Value::Array(_) => None,
    }
}

/// Validation trait for configuration values.
///
/// Configuration is primarily validated with JSON Schema. But not all invalid configurations can
/// be prevented that way -- for example, encoding a constraint across different members of an
/// object can be difficult or impossible. The `Validate` trait supports running additional
/// validations on top of JSON Schema.
///
/// Most of the time, you should not use the `Validate` trait directly, but instead use
/// `#[config(validate)]` attributes. You can implement the `Validate` trait to use a custom type
/// as a configuration value.
///
/// # Lifecycle
///
/// Custom validation works on the actual Rust types. This means that any error that occurs
/// _before_ values are deserialized into Rust types short-circuits validation. Custom validation
/// can only enforce _additional constraints_ on top of the other steps.
///
/// One way this can manifest is that a user might get a single JSON schema validation error for a
/// field, but once they fix it, they might start getting an unrelated custom validation error for
/// a different field. This is similar to how fixing a function signature error in your Rust code
/// can make your code reach the "next stage" of compilation, so after fixing the one error you
/// might get dozens of new borrow-checker errors.
///
/// # Secrets
///
/// A field declared as [`apollo_redaction::Redacted`] is kept out of every diagnostic this crate
/// produces on its own, and out of the document snippet printed around them. A message *you*
/// compose is yours: if you format the output of `unredact()` into it, it is reported exactly as
/// written.
///
/// [`ErrorCollector::report_simple`] applies one narrow backstop -- it blanks a message that
/// quotes the field's own value verbatim -- but that is a safety net for the obvious mistake, not
/// a guarantee. It cannot recognise a secret you have altered on the way into the message, by
/// truncating it, changing its case, or interpolating it into a larger string.
/// [`ErrorCollector::report`] applies no check at all, because the message belongs to a
/// [`miette::Diagnostic`] the caller built.
///
/// Describe what is wrong instead of quoting what was given:
///
/// ```text
/// good: password must be at least 16 characters
/// bad:  password "hunter2" is too short
/// ```
pub trait Validate {
    /// The default implementation of `validate` accepts all inputs.
    fn validate<'a>(&self, _errors: ErrorCollector<'a>) {}
}

// Implement a wildcard `Validate` for a bunch of types, accepting any input as valid.
impl Validate for bool {}
impl Validate for i8 {}
impl Validate for u8 {}
impl Validate for i16 {}
impl Validate for u16 {}
impl Validate for i32 {}
impl Validate for u32 {}
impl Validate for i64 {}
impl Validate for u64 {}
impl Validate for isize {}
impl Validate for usize {}
impl Validate for std::num::NonZeroI8 {}
impl Validate for std::num::NonZeroU8 {}
impl Validate for std::num::NonZeroI16 {}
impl Validate for std::num::NonZeroU16 {}
impl Validate for std::num::NonZeroI32 {}
impl Validate for std::num::NonZeroU32 {}
impl Validate for std::num::NonZeroI64 {}
impl Validate for std::num::NonZeroU64 {}
impl Validate for std::num::NonZeroIsize {}
impl Validate for std::num::NonZeroUsize {}
impl Validate for str {}
impl Validate for String {}
impl Validate for () {}

// Blanket impl for Redacted<T> - delegates validation to the inner type.
// This allows any type that implements Validate to be wrapped in Redacted
// without needing a separate impl.
impl<T: Validate, R> Validate for Redacted<T, R> {
    fn validate<'a>(&self, errors: ErrorCollector<'a>) {
        self.unredact().validate(errors);
    }
}

/// Validate a programmatically created value.
///
/// This is intended for use in testing custom validation rules, so you can
/// create a Rust value and just run the validator.
///
/// In the real world, configurations should be deserialized with [`crate::parse_yaml`], and
/// validation will be done by the apollo-configuration crate.
///
/// We also recommend using YAML configurations in tests as much as possible, to make sure
/// that you're testing configurations that your users can actually write.
pub fn validate<T: Validate>(value: T) -> Result<T, ValidationErrors> {
    let location_data = YamlLocationData::empty();
    let provenance_map = ProvenanceMap::default();
    // No YAML was ever parsed, so there is nothing to redact: an empty schema carries no secret
    // annotation, and the empty document has no node for one to sit on.
    let empty = Value::Object(Default::default());
    let redaction = Redaction::compute(&location_data, &empty);

    let mut errors = vec![];
    value.validate(ErrorCollector::new(
        &location_data,
        &provenance_map,
        &empty,
        // Nothing is injected here, so the schema is only ever consulted for a value that came
        // from outside the document. An empty one is never reached.
        &empty,
        &redaction,
        &mut errors,
    ));

    if errors.is_empty() {
        Ok(value)
    } else {
        Err(ValidationErrors {
            source_code: Arc::from(""),
            errors,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::ErrorCollector;
    use super::Validate;
    use super::validate;

    #[test]
    fn programmatic_validation() {
        validate("".to_string()).expect("should pass for a simple value");
        validate(0).expect("should pass for a primitive value");

        #[derive(Debug)]
        struct Config {
            #[expect(unused)]
            a: usize,
            #[expect(unused)]
            b: usize,
        }
        impl Validate for Config {
            fn validate(&self, mut errors: ErrorCollector<'_>) {
                errors.nest("a").report_simple("always wrong");
                errors.nest("b").report_simple("never correct");
            }
        }

        let err = validate(Config { a: 0, b: 1 }).expect_err("should return errors");
        assert_eq!(err.errors.len(), 2);
    }
}
