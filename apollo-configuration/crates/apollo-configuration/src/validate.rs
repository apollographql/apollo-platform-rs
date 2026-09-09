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
pub struct ErrorCollector<'e> {
    context: &'e ValidationContext<'e>,
    errors: &'e mut Vec<Box<dyn Diagnostic + Send + Sync + 'static>>,
    path: Location,
}

pub(crate) struct ValidationContext<'e> {
    pub(crate) standalone: bool,
    pub(crate) location_data: &'e YamlLocationData,
    pub(crate) injected: &'e ProvenanceMap,
    /// Configuration values after injection and expansion.
    pub(crate) json_instance: &'e Value,
    // Injected values need schema-based secret checks because they have no YAML spans.
    pub(crate) schema: &'e Value,
    pub(crate) redaction: &'e Redaction,
}

impl<'e> ErrorCollector<'e> {
    pub(crate) fn new(
        context: &'e ValidationContext<'e>,
        errors: &'e mut Vec<Box<dyn Diagnostic + Send + Sync + 'static>>,
    ) -> Self {
        Self {
            context,
            errors,
            path: Location::new(),
        }
    }

    /// Borrow a collector at the same configuration path, for validating a wrapper's inner value.
    pub fn inner(&mut self) -> ErrorCollector<'_> {
        ErrorCollector {
            context: self.context,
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
            context: self.context,
            errors: self.errors,
            path: self.path.join(segment),
        }
    }

    /// The original YAML span, including any value replaced by an injection.
    fn raw_span_opt(&self) -> Option<miette::SourceSpan> {
        self.context.location_data.resolve_instance_span(&self.path)
    }

    fn raw_span(&self) -> miette::SourceSpan {
        self.raw_span_opt()
            .unwrap_or_else(|| miette::SourceSpan::new(0.into(), 0))
    }

    /// The document text `span` covers, exactly as written.
    fn raw_text(&self, span: miette::SourceSpan) -> &str {
        let source = &self.context.location_data.source_code;
        &source[span.offset()..span.offset() + span.len()]
    }

    /// The expanded value at the current location.
    fn json_value(&self) -> Option<&Value> {
        let mut value = self.context.json_instance;
        for segment in self.path.iter() {
            value = match segment {
                LocationSegment::Property(name) => value.get(name.as_ref())?,
                LocationSegment::Index(index) => value.get(index)?,
            };
        }
        Some(value)
    }

    /// The current value's span in the document attached to the diagnostic.
    ///
    /// Returns `None` when the value has no document location, including injected overrides.
    /// Use `Option<SourceSpan>` for a `#[label]` field so a missing span omits the label.
    pub fn span(&self) -> Option<miette::SourceSpan> {
        // Check provenance because an injected value may override an existing document span.
        if self.injected_source().is_some() {
            return None;
        }
        Some(self.context.redaction.map_span(self.raw_span_opt()?))
    }

    /// Add label text to [`Self::span`], returning `None` when the value has no document span.
    ///
    /// Collect labels with `[a.label("…"), b.label("…")].into_iter().flatten()`. Use
    /// [`Self::report_at`] to name the fields involved in an error.
    pub fn label(&self, text: impl Into<String>) -> Option<miette::LabeledSpan> {
        Some(miette::LabeledSpan::at(self.span()?, text))
    }

    fn injected_source(&self) -> Option<&Provenance> {
        self.context.injected.lookup(self.path.as_str())
    }

    /// Report a validation error at the current location.
    ///
    /// Accepts any [`miette::Diagnostic`]. Use [`apollo_errors`] for Apollo error code support.
    ///
    /// Names the environment variable or flag that supplied the current value, if injected.
    ///
    /// The message is not masked. Callers must keep sensitive values out of it; see [`Validate`].
    pub fn report(&mut self, diag: impl Diagnostic + Send + Sync + 'static) {
        self.report_at(std::iter::empty::<&str>(), diag);
    }

    /// Report an error involving child properties or array indices of the current location.
    ///
    /// Names injection sources for the current location and the supplied children. Build any
    /// document labels with [`Self::span`] or [`Self::label`]. The message is not masked.
    ///
    /// For example, `errors.report_at(["left", "right"], diagnostic)` attributes a constraint
    /// involving both fields. Use [`Self::nest`] to select their containing object first.
    pub fn report_at<'a>(
        &mut self,
        locations: impl IntoIterator<Item = impl Into<LocationSegment<'a>>>,
        diag: impl Diagnostic + Send + Sync + 'static,
    ) {
        let provenance = self.report_provenance(locations);
        self.push(diag, provenance);
    }

    fn push(&mut self, diag: impl Diagnostic + Send + Sync + 'static, provenance: Option<String>) {
        match provenance {
            None => self.errors.push(Box::new(diag)),
            Some(provenance) => self.errors.push(Box::new(InjectedDiagnostic {
                inner: Box::new(diag),
                provenance,
            })),
        }
    }

    /// Report a simple validation error at the current location.
    ///
    /// Document values receive a span label. Injected values receive help text naming their
    /// environment variable or command-line flag.
    ///
    /// For an injected value, replaces the message with `value failed custom validation` if it
    /// contains a nonempty string leaf from that value. Numbers and booleans are checked only
    /// when the current schema location is marked secret. These are literal substring checks.
    ///
    /// Standalone [`validate`] masks all simple messages because it has no source values to check.
    /// Use [`Self::report`] with [`apollo_errors`] for a diagnostic with an error code.
    pub fn report_simple(&mut self, message: impl Display) {
        self.report_simple_at(std::iter::empty::<&str>(), message);
    }

    /// Like [`Self::report_simple`], also naming injection sources for the supplied child
    /// properties or array indices. The document label and masking check use the current location.
    pub fn report_simple_at<'a>(
        &mut self,
        locations: impl IntoIterator<Item = impl Into<LocationSegment<'a>>>,
        message: impl Display,
    ) {
        const MASKED: &str = "value failed custom validation";
        let message = if self.context.standalone {
            MASKED.to_string()
        } else {
            message.to_string()
        };
        let current_injected = self.injected_source().is_some();
        let provenance = self.report_provenance(locations);
        if current_injected {
            let quotes_value = crate::secrets::injected_message_quotes_value(
                self.context.schema,
                &self.path,
                &message,
                self.json_value(),
            );
            // The diagnostic already carries the source in its help text.
            return self.push(
                InjectedValueError {
                    message: if quotes_value {
                        MASKED.to_string()
                    } else {
                        message
                    },
                    provenance: provenance.expect("current path is injected"),
                },
                None,
            );
        }
        let raw_span = self.raw_span();
        let message = if self.context.redaction.is_secret(raw_span)
            && self.message_quotes_secret(raw_span, &message)
        {
            MASKED.to_string()
        } else {
            message
        };
        let label = self.context.redaction.map_span(raw_span);
        self.push(ValidationError { label, message }, provenance)
    }

    fn report_provenance<'a>(
        &self,
        locations: impl IntoIterator<Item = impl Into<LocationSegment<'a>>>,
    ) -> Option<String> {
        let mut sources = Vec::new();
        self.push_provenance(self.path.as_str(), &mut sources);
        for location in locations {
            self.push_provenance(self.path.join(location).as_str(), &mut sources);
        }
        if sources.is_empty() {
            None
        } else {
            Some(sources.join("\n"))
        }
    }

    fn push_provenance(&self, pointer: &str, sources: &mut Vec<String>) {
        if let Some(source) = self.context.injected.lookup(pointer) {
            let text = source.to_string();
            if !sources.contains(&text) {
                sources.push(text);
            }
        }
    }

    // Check both YAML text and decoded values: messages can contain expanded variables or
    // unquoted strings. Empty values match every message, so exclude them.
    fn message_quotes_secret(&self, raw_span: miette::SourceSpan, message: &str) -> bool {
        let quoted = |candidate: &str| !candidate.is_empty() && message.contains(candidate);

        quoted(strip_matching_quotes(self.raw_text(raw_span)))
            || self
                .json_value()
                .and_then(crate::secrets::json_scalar_as_text)
                .is_some_and(|expanded| quoted(&expanded))
    }

    /// Returns the number of errors already reported.
    ///
    /// Includes errors from other fields and earlier list items.
    pub fn len(&self) -> usize {
        self.errors.len()
    }

    /// Returns true if no errors have been reported.
    pub fn is_empty(&self) -> bool {
        self.errors.is_empty()
    }
}

/// Add custom validation with `#[config(validate = your_function)]`. Implement this trait
/// when defining a custom configuration type.
///
/// Validation runs after schema checking and deserialization succeed. Report failures through
/// [`ErrorCollector`].
///
/// Keep secrets out of custom messages, including values obtained through `unredact()`.
/// Describe the constraint, such as "password must be at least 16 characters".
/// [`ErrorCollector::report_simple`] checks for literal secret values, but cannot reliably
/// detect transformed or truncated secrets. [`ErrorCollector::report`] preserves messages as supplied.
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
/// Simple error messages are replaced with `value failed custom validation`: this entry point
/// has no document or schema to identify secrets. Structured diagnostics supplied through
/// [`ErrorCollector::report`] remain the caller's responsibility.
///
/// Use [`crate::parse_yaml`] when possible to retain source locations and detailed messages.
pub fn validate<T: Validate>(value: T) -> Result<T, ValidationErrors> {
    let location_data = YamlLocationData::empty();
    // There is no document or schema to identify secrets in standalone validation.
    let empty = Value::Object(Default::default());
    let redaction = Redaction::compute(&location_data, &empty);
    let injected = ProvenanceMap::default();

    let mut errors = vec![];
    let context = ValidationContext {
        standalone: true,
        location_data: &location_data,
        injected: &injected,
        json_instance: &empty,
        schema: &empty,
        redaction: &redaction,
    };
    value.validate(ErrorCollector::new(&context, &mut errors));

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
