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
use std::cell::RefCell;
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
    context: &'e ValidationContext<'e>,
    errors: &'e mut Vec<Box<dyn Diagnostic + Send + Sync + 'static>>,
    path: Location,
}

/// Everything an [`ErrorCollector`] consults that is the same for every location in one parse.
pub(crate) struct ValidationContext<'e> {
    pub(crate) location_data: &'e YamlLocationData,
    pub(crate) injected: &'e ProvenanceMap,
    /// The document after environment-variable expansion.
    pub(crate) json_instance: &'e Value,
    /// The generated schema, for the secret check an injected value cannot make from a span.
    pub(crate) schema: &'e Value,
    pub(crate) redaction: &'e Redaction,
    /// Paths whose [`ErrorCollector::span`] or [`ErrorCollector::label`] was taken, so a later
    /// [`ErrorCollector::report`] at an ancestor can still name an injection on a child.
    pub(crate) consulted: RefCell<Vec<String>>,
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

    /// Produce a validator for an "inner" type. This means a type that's nested in Rust-land, but
    /// not in the source YAML.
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

    /// The current location's span in the original document, or `None` when the location has no
    /// place in the document — an injected value never appeared there.
    fn raw_span_opt(&self) -> Option<miette::SourceSpan> {
        self.context.location_data.resolve_instance_span(&self.path)
    }

    /// [`Self::raw_span_opt`], collapsing "not in the document" to an empty span, for the internal
    /// callers that need one either way.
    fn raw_span(&self) -> miette::SourceSpan {
        self.raw_span_opt()
            .unwrap_or_else(|| miette::SourceSpan::new(0.into(), 0))
    }

    /// The document text `span` covers, exactly as written.
    fn raw_text(&self, span: miette::SourceSpan) -> &str {
        let source = &self.context.location_data.source_code;
        &source[span.offset()..span.offset() + span.len()]
    }

    /// The current location's value in `json_instance`, navigating `self.path` one segment at a
    /// time. `json_instance` is the document after environment-variable expansion, so this is
    /// where a `${env.NAME}` reference's resolved value lives — `self.raw_text` only ever sees
    /// the unexpanded `${env.NAME}` text.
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

    /// The current location's span in the document, resolved against the document the resulting
    /// diagnostic carries. Use it to build a diagnostic of your own and hand it to
    /// [`Self::report`].
    ///
    /// `None` when the value *in effect* did not come from the document —
    /// [`crate::ParseYamlOptions::inject`] supplied it from an environment variable or a flag.
    /// That includes a path the document does have a line for but an injection overrode: the line
    /// is still there, and labelling it would point at a value no longer in effect.
    ///
    /// Give the label `None` too: `#[label]` on an `Option<SourceSpan>` renders no label at all,
    /// and [`Self::report`] names the source that supplied the value instead.
    ///
    /// Taking the span records this location for the next [`Self::report`] or
    /// [`Self::report_simple`] at this path or an ancestor, so a diagnostic built at a parent
    /// still names an injection on a child whose label was gathered here.
    pub fn span(&self) -> Option<miette::SourceSpan> {
        self.record_consulted();
        // A document span exists for a path an injection *overrode* as well as for one it left
        // alone, and pointing at it would blame the operator for text that is no longer in
        // effect. Provenance decides, not the presence of a span.
        if self.injected_source().is_some() {
            return None;
        }
        Some(self.context.redaction.map_span(self.raw_span_opt()?))
    }

    /// [`Self::span`] as a `miette` label, or `None` for a value that came from outside the
    /// document and has no line to point at. Collect several with
    /// `[a.label("…"), b.label("…")].into_iter().flatten()` to build a multi-label diagnostic
    /// for [`Self::report`].
    pub fn label(&self, text: impl Into<String>) -> Option<miette::LabeledSpan> {
        Some(miette::LabeledSpan::at(self.span()?, text))
    }

    /// The injection that supplied the value at the current location, or `None` when it came from
    /// the document (see [`crate::ParseYamlOptions::inject`]).
    fn injected_source(&self) -> Option<&Provenance> {
        self.context.injected.lookup(self.path.as_str())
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
    /// reported with the environment variable or flag that set it attached. The same applies to a
    /// child whose [`Self::span`] or [`Self::label`] was taken for this diagnostic: a
    /// cross-field error reported at the parent still names the injection, instead of dropping
    /// the child's label and saying nothing about where the value came from.
    ///
    /// The diagnostic itself is untouched -- its message, its code, anything it labels -- so this
    /// costs the caller nothing and applies however they chose to report.
    pub fn report(&mut self, diag: impl Diagnostic + Send + Sync + 'static) {
        let source = self.take_report_provenance();
        self.push(diag, source);
    }

    /// Record `diag`, attaching `provenance` as a `#[help]` when the value came from outside the
    /// document.
    ///
    /// The one place that decides whether a diagnostic gets wrapped, so a diagnostic that already
    /// carries its own provenance passes `None` and is not given it twice.
    fn push(&mut self, diag: impl Diagnostic + Send + Sync + 'static, provenance: Option<String>) {
        match provenance {
            None => self.errors.push(Box::new(diag)),
            Some(provenance) => self.errors.push(Box::new(InjectedDiagnostic {
                inner: Box::new(diag),
                provenance,
            })),
        }
    }

    /// Report a validation error at the current location. This is intended for one-off, simple,
    /// single-field errors pointing at the current value.
    ///
    /// When the value came from the document, the error labels its span. When it was injected by
    /// [`crate::ParseYamlOptions::inject`] instead, the error names the environment variable or
    /// CLI flag that set it, since there is no document span to label. In that case, the current
    /// value's own text is also scrubbed out of `message` — the same masking a JSON-schema or
    /// deserialize error gets — even if you formatted the value into `message` yourself.
    ///
    /// A parent-level call still names an injection on a child whose [`Self::span`] was taken
    /// for this error, the same way [`Self::report`] does.
    ///
    /// We generally recommend you use [`apollo_errors`] for errors, even configuration validation
    /// errors, for example for its error codes.
    pub fn report_simple(&mut self, message: impl Display) {
        const MASKED: &str = "value failed custom validation";
        let message = message.to_string();
        // Provenance is taken before the document vs injected split so a parent-level call still
        // names a child whose [`Self::span`] was taken for this error.
        let current_injected = self.injected_source().is_some();
        let provenance = self.take_report_provenance();
        if current_injected {
            let quotes_value = crate::secrets::injected_message_quotes_value(
                self.context.schema,
                &self.path,
                &message,
                self.json_value(),
            );
            // `InjectedValueError` carries the provenance as its own `#[help]`, so it is pushed
            // without wrapping -- wrapping would render the message and the help twice each.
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
        // A `Validate` impl that formats a `Redacted<T>` field's own decoded value into its
        // message (`format!("{value} is not allowed", value = field.unredact())`) is the one
        // way a secret can still reach a diagnostic after `Redacted<T>`'s own scrubbing
        // withholds it from the deserialization error `parse_yaml` produces instead. Only
        // replace the message when it actually contains that value: a validator is free to
        // describe *something about* a secret field (its scheme, its length) without quoting
        // the field itself, and that description isn't what this is guarding against.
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

    fn record_consulted(&self) {
        self.context
            .consulted
            .borrow_mut()
            .push(self.path.to_string());
    }

    /// Provenance for this report: the current path, plus every nested path whose span was taken
    /// for a label on this diagnostic. Nested entries are consumed so a later report at a
    /// different ancestor does not inherit them; paths outside this location stay queued.
    fn take_report_provenance(&self) -> Option<String> {
        let mut sources = Vec::new();
        self.push_provenance(self.path.as_str(), &mut sources);
        self.context.consulted.borrow_mut().retain(|pointer| {
            if pointer_is_under(self.path.as_str(), pointer) {
                self.push_provenance(pointer, &mut sources);
                false
            } else {
                true
            }
        });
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
                .and_then(crate::secrets::json_scalar_as_text)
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

/// Whether `child` is `parent` or a path underneath it, compared at segment boundaries.
fn pointer_is_under(parent: &str, child: &str) -> bool {
    parent.is_empty()
        || child == parent
        || (child.len() > parent.len()
            && child.as_bytes()[parent.len()] == b'/'
            && child.starts_with(parent))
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
    // No YAML was ever parsed, so there is nothing to redact: an empty schema carries no secret
    // annotation, and the empty document has no node for one to sit on.
    let empty = Value::Object(Default::default());
    let redaction = Redaction::compute(&location_data, &empty);
    let injected = ProvenanceMap::default();

    let mut errors = vec![];
    // Nothing is injected here, so the schema is only ever consulted for a value that came from
    // outside the document -- which cannot happen without a document to inject into.
    let context = ValidationContext {
        location_data: &location_data,
        injected: &injected,
        json_instance: &empty,
        schema: &empty,
        redaction: &redaction,
        consulted: RefCell::new(Vec::new()),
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
