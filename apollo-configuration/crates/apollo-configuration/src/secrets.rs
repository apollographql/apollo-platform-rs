//! Finds the configuration values a `Redacted<T>` field owns, and builds a copy of the document
//! with those values blanked out for attaching to a diagnostic.
//!
//! `Redacted<T>` only exists once a value has been deserialized into a typed struct. Schema
//! validation runs earlier than that, directly on the untyped [`serde_json::Value`], so at that
//! point there is no `Redacted<T>` to ask. [`apollo_redaction::SECRET_SCHEMA_KEY`] is how the
//! schema itself carries the answer forward: this module walks the generated schema next to the
//! instance it validated, and treats every value whose schema is annotated as secret.

use std::collections::HashSet;
use std::sync::Arc;

use apollo_redaction::SECRET_SCHEMA_KEY;
use jsonschema::paths::Location;
use jsonschema::paths::LocationSegment;
use miette::SourceSpan;
use serde_json::Value;

use crate::YamlLocationData;

/// What a secret value is replaced by in a diagnostic's copy of the document. Fixed-width
/// replacement isn't needed: [`Redaction::map_span`] recomputes every other span against the
/// resulting text rather than assuming byte lengths are preserved.
const PLACEHOLDER: &str = "[REDACTED]";

/// A byte range in the original document holding a value that must not reach a diagnostic.
struct SecretSpan {
    start: usize,
    end: usize,
}

/// What [`walk`] collects a secret schema's span into: `to_blank` when it should be replaced by
/// [`PLACEHOLDER`] in the snippet, and `all_locations` regardless, for
/// [`Redaction::is_secret`] to check messages against. Bundled into one argument so `walk` stays
/// under clippy's argument-count limit.
struct SecretSpans {
    to_blank: Vec<SecretSpan>,
    all_locations: Vec<SecretSpan>,
}

/// The redactions computed for one parse of one document: a copy of the source with every secret
/// value's span replaced by [`PLACEHOLDER`], and the means to carry a [`SourceSpan`] computed
/// against the original document over to that copy.
pub(crate) struct Redaction {
    redacted_source: Arc<str>,
    // Sorted by `start` and merged so no two entries overlap. Two schema alternatives (`oneOf`/
    // `anyOf` — two variants of an untagged enum sharing a field name, say) can each mark the same
    // document location secret, and the blanking loop that builds `redacted_source` assumes
    // disjoint, non-decreasing spans.
    spans: Vec<SecretSpan>,
    // Every secret value's span, including a bare `${env.NAME}` reference that `spans` leaves
    // out so its variable name stays visible in the snippet. `is_secret` must still catch those:
    // a schema-validation error can embed the env var's expanded value in its own message even
    // though the snippet next to it never shows it. Merged the same way as `spans`, for the same
    // reason.
    secret_locations: Vec<SecretSpan>,
}

/// Sort `spans` by `start` and merge any that overlap or touch, so the result is a strictly
/// increasing sequence of disjoint ranges. Two schema alternatives that both mark the same
/// document location secret each push their own `SecretSpan` for it; without merging, the
/// blanking loop in [`Redaction::compute`] would walk backwards from a later span into an earlier
/// one and panic slicing `source[cursor..span.start]`.
///
/// Empty spans are dropped rather than merged. A key written with no value at all -- `password:`
/// -- is still at a secret schema path, so the walk marks it, but the node it marks covers no
/// text. Blanking such a span would splice the placeholder in without replacing anything, gluing
/// it onto whatever text neighbours that offset (`password[REDACTED]:`) and leaving a document the
/// labels no longer line up against. There is nothing to hide in a value that was never written,
/// so dropping it costs nothing.
fn merge_spans(mut spans: Vec<SecretSpan>) -> Vec<SecretSpan> {
    spans.retain(|span| span.start < span.end);
    spans.sort_by_key(|span| span.start);
    let mut merged: Vec<SecretSpan> = Vec::with_capacity(spans.len());
    for span in spans {
        match merged.last_mut() {
            Some(last) if span.start <= last.end => last.end = last.end.max(span.end),
            _ => merged.push(span),
        }
    }
    merged
}

impl Redaction {
    /// Walk `schema` (as generated for the type `instance` was validated against) alongside
    /// `instance`, collecting the span of every value the schema marks secret, and build the
    /// redacted copy of `location_data`'s source those spans are replaced in.
    pub(crate) fn compute(
        location_data: &YamlLocationData,
        schema: &Value,
        instance: &Value,
    ) -> Self {
        let mut collected = SecretSpans {
            to_blank: Vec::new(),
            all_locations: Vec::new(),
        };
        let mut seen_refs: HashSet<(Location, String)> = HashSet::new();
        walk(
            location_data,
            schema,
            schema,
            instance,
            &Location::new(),
            &mut seen_refs,
            &mut collected,
        );
        let SecretSpans {
            to_blank,
            all_locations,
        } = collected;
        let spans = merge_spans(to_blank);
        let secret_locations = merge_spans(all_locations);

        let source = &location_data.source_code;
        let mut redacted_source = String::with_capacity(source.len());
        let mut cursor = 0;
        for span in &spans {
            redacted_source.push_str(&source[cursor..span.start]);
            redacted_source.push_str(PLACEHOLDER);
            cursor = span.end;
        }
        redacted_source.push_str(&source[cursor..]);

        Self {
            redacted_source: Arc::from(redacted_source),
            spans,
            secret_locations,
        }
    }

    /// The copy of the document to attach to a diagnostic's `#[source_code]` in place of the
    /// real one.
    pub(crate) fn source_code(&self) -> Arc<str> {
        self.redacted_source.clone()
    }

    /// Carry a [`SourceSpan`] resolved against the original document over to
    /// [`Redaction::source_code`], shifting it by however much the redactions before it changed
    /// the byte count. An endpoint that falls inside a secret span — a nested field of a
    /// `Redacted<Struct>`, say — maps into the placeholder that now stands in for that whole
    /// span, rather than pointing at bytes the redacted document no longer has.
    pub(crate) fn map_span(&self, span: SourceSpan) -> SourceSpan {
        let start = self.map_offset(span.offset());
        let end = self.map_offset(span.offset() + span.len());
        SourceSpan::new(start.into(), end.saturating_sub(start))
    }

    /// [`Redaction::map_span`] for a label that may not have resolved to a span at all.
    pub(crate) fn map_span_option(&self, span: Option<SourceSpan>) -> Option<SourceSpan> {
        span.map(|span| self.map_span(span))
    }

    /// Whether `span`, resolved against the original document, falls inside a value the schema
    /// marked secret. A diagnostic whose own label is secret must have its message scrubbed too:
    /// the snippet alone no longer shows the value, but the message text still can — a custom
    /// `Validate` impl formatting the field's own decoded value into its message, say. This
    /// checks every secret location, including a bare `${env.NAME}` reference the snippet leaves
    /// visible — validation error messages can embed that variable's expanded value even when
    /// its span was exempted from the blanked-out snippet. Endpoints are treated as touching
    /// rather than strictly separate, which also makes a zero-length `span` — the point where a
    /// `null` field's own span collapses to nothing — match a secret it sits exactly at the edge
    /// of.
    pub(crate) fn is_secret(&self, span: SourceSpan) -> bool {
        let start = span.offset();
        let end = start + span.len();
        self.secret_locations
            .iter()
            .any(|s| s.start <= start && end <= s.end)
    }

    /// [`Redaction::is_secret`], widened to also match when a secret sits inside `span` rather
    /// than the other way around. Only call this for an error kind whose `jsonschema` message
    /// serializes the whole instance subtree at its own path — `anyOf`, `oneOf`, `type`, `enum`,
    /// `const` — since that's the shape that lets an ancestor's label (an `Option<T>` field's
    /// `anyOf` wrapper, say) embed a descendant secret's value verbatim in its own message. A
    /// `required` or `additionalProperties` error's label can be just as broad — it resolves to
    /// the object a property is missing from, or the whole document — but its message only names
    /// a field, so widening there would scrub a message that never risked exposing a value.
    pub(crate) fn is_secret_or_encloses_one(&self, span: SourceSpan) -> bool {
        let start = span.offset();
        let end = start + span.len();
        self.secret_locations
            .iter()
            .any(|s| start <= s.end && s.start <= end)
    }

    fn map_offset(&self, offset: usize) -> usize {
        let mut shifted = offset;
        for span in &self.spans {
            if span.end <= offset {
                shifted += PLACEHOLDER.len();
                shifted -= span.end - span.start;
            } else if span.start <= offset {
                // `offset` lands inside this span rather than before or after it: a nested
                // field's own span, when the secret wraps a struct instead of a scalar. `shifted`
                // at this point is `offset` shifted only by spans strictly before it, so
                // subtracting `offset - span.start` recovers where `span.start` itself landed in
                // the redacted text. Clamping into the placeholder's width maps any point inside
                // the old span onto the placeholder that replaced it, instead of onto bytes the
                // redacted document no longer has.
                let span_start_in_redacted = shifted - (offset - span.start);
                let span_end_in_redacted = span_start_in_redacted + PLACEHOLDER.len();
                return shifted.clamp(span_start_in_redacted, span_end_in_redacted);
            }
        }
        shifted
    }
}

/// Whether `text`, exactly as written in the document, is nothing but one `${env.NAME}`
/// reference, with no `:-` fallback default. That's the shape a bare environment-variable
/// reference leaves behind: the secret value itself lives in the environment and never appears
/// in `text`, so redacting it would only hide the variable name a reader needs to diagnose a
/// missing or malformed value. Surrounding quotes are stripped before the check, since a quoted
/// scalar's span includes them.
///
/// Anything else is redacted: a literal value, a placeholder mixed with literal text, or a
/// `${env.NAME:-literal}` fallback default, whose text after `:-` is a literal secret rather than
/// a reference to one.
fn is_bare_expansion(text: &str) -> bool {
    let text = strip_matching_quotes(text);
    let Some(inner) = text.strip_prefix("${") else {
        return false;
    };
    // The `}` that closes this `${` must be the last character of the token. A value like
    // `${env.X}extra}` also ends in `}`, but the brace that actually matches the opening `${`
    // sits mid-string, with literal text after it — that's a literal value, not a bare reference,
    // and checking only `ends_with('}')` would miss the trailing text and redact nothing.
    let Some(close) = inner.find('}') else {
        return false;
    };
    close == inner.len() - 1 && !inner[..close].contains(":-")
}

/// Strip one matching pair of surrounding `"` or `'` characters from `text`, if present.
pub(crate) fn strip_matching_quotes(text: &str) -> &str {
    let bytes = text.as_bytes();
    if bytes.len() >= 2
        && (bytes[0] == b'"' || bytes[0] == b'\'')
        && bytes[0] == bytes[bytes.len() - 1]
    {
        &text[1..text.len() - 1]
    } else {
        text
    }
}

/// Resolve a `$ref` against `root_schema`, following the two shapes `schemars` generates: a
/// pointer into `$defs`, and the bare `#` it emits for a type that refers to itself when that type
/// is the root of the schema rather than an entry in `$defs`. Returns `schema` unchanged if it
/// isn't a `$ref`, or if the reference can't be resolved.
fn resolve_ref<'a>(root_schema: &'a Value, schema: &'a Value) -> &'a Value {
    schema
        .get("$ref")
        .and_then(Value::as_str)
        .and_then(|reference| match reference {
            "#" => Some(root_schema),
            _ => reference
                .strip_prefix("#/$defs/")
                .and_then(|name| root_schema.get("$defs")?.get(name)),
        })
        .unwrap_or(schema)
}

/// The subschema that governs an object's `key`, checked in the order `properties`,
/// `additionalProperties`, `patternProperties`. A map keyed by anything other than a plain string
/// (an enum key, for instance) gets a `patternProperties` entry from `schemars` instead of
/// `additionalProperties`; a map schema names exactly one value type regardless of how many key
/// patterns select it, so the first entry covers every key without needing to match the pattern
/// itself.
fn subschema_for_key<'a>(schema: &'a Value, key: &str) -> Option<&'a Value> {
    schema
        .get("properties")
        .and_then(Value::as_object)
        .and_then(|properties| properties.get(key))
        .or_else(|| {
            schema
                .get("additionalProperties")
                .filter(|value| value.is_object())
        })
        .or_else(|| {
            schema
                .get("patternProperties")
                .and_then(Value::as_object)
                .and_then(|patterns| patterns.values().next())
        })
}

/// Whether `instance`'s own JSON type rules out following it into `schema`'s `properties` or
/// `items`: an object instance where `schema` only offers `items`, an array instance where it
/// only offers `properties`/`additionalProperties`/`patternProperties`, or any scalar instance
/// where `schema` offers either. A schema that offers neither — expressing its shape entirely
/// through `oneOf`/`anyOf` alternatives, for instance — never diverges here: `walk`'s existing
/// alternative loop is what recurses into that case, unchanged by this check.
fn shape_diverges(schema: &Value, instance: &Value) -> bool {
    let object_shaped = schema.get("properties").is_some()
        || schema
            .get("additionalProperties")
            .is_some_and(Value::is_object)
        || schema.get("patternProperties").is_some();
    let array_shaped = schema.get("items").is_some_and(Value::is_object);

    match instance {
        Value::Object(_) => array_shaped && !object_shaped,
        Value::Array(_) => object_shaped && !array_shaped,
        _ => object_shaped || array_shaped,
    }
}

/// Whether a secret schema is reachable anywhere under `schema`, through `properties`, `items`,
/// `additionalProperties`, `patternProperties`, `oneOf`/`anyOf`, or a `$ref` — used by [`walk`]
/// once [`shape_diverges`] has already ruled out following `instance` into `schema` structurally,
/// to decide whether the mismatched node still needs blanking as a whole.
fn schema_subtree_has_secret(root_schema: &Value, schema: &Value) -> bool {
    fn inner(root_schema: &Value, schema: &Value, seen_refs: &mut HashSet<String>) -> bool {
        let reference = schema.get("$ref").and_then(Value::as_str);
        if let Some(reference) = reference
            && !seen_refs.insert(reference.to_string())
        {
            // Already on this recursion path: a self-referential schema, not a secret leaf.
            return false;
        }
        let schema = resolve_ref(root_schema, schema);

        let found = schema.get(SECRET_SCHEMA_KEY).and_then(Value::as_bool) == Some(true)
            || schema
                .get("properties")
                .and_then(Value::as_object)
                .is_some_and(|properties| {
                    properties
                        .values()
                        .any(|subschema| inner(root_schema, subschema, seen_refs))
                })
            || schema
                .get("additionalProperties")
                .filter(|value| value.is_object())
                .is_some_and(|subschema| inner(root_schema, subschema, seen_refs))
            || schema
                .get("patternProperties")
                .and_then(Value::as_object)
                .is_some_and(|patterns| {
                    patterns
                        .values()
                        .any(|subschema| inner(root_schema, subschema, seen_refs))
                })
            || schema
                .get("items")
                .filter(|value| value.is_object())
                .is_some_and(|subschema| inner(root_schema, subschema, seen_refs))
            || ["oneOf", "anyOf"].iter().any(|keyword| {
                schema
                    .get(*keyword)
                    .and_then(Value::as_array)
                    .is_some_and(|alternatives| {
                        alternatives
                            .iter()
                            .any(|alternative| inner(root_schema, alternative, seen_refs))
                    })
            });

        if let Some(reference) = reference {
            seen_refs.remove(reference);
        }
        found
    }

    inner(root_schema, schema, &mut HashSet::new())
}

/// Recurse through `schema` and `instance` together, extending `location` at every step, and
/// record the span of any value whose (`$ref`-resolved) schema carries [`SECRET_SCHEMA_KEY`]
/// into `spans` (see [`SecretSpans`]).
///
/// Recursion stops at the first secret schema on a path: `Redacted<T>` covers everything under
/// it, so nothing nested inside needs its own check. `seen_refs` guards against a schema that
/// refers back to itself at the *same* location — the `oneOf`/`anyOf` loop below can revisit a
/// `$ref` without `instance` or `location` changing, which is what would otherwise recurse
/// forever. Descent through `properties`/`items` always advances `location` and follows a
/// strictly smaller piece of `instance`, so it terminates on its own: a recursive type (a struct
/// holding an `Option<Box<Self>>`) re-enters the same `$ref` at a new, deeper `location`, which
/// this guard — keyed on the pair, not the reference alone — must tell apart from a true cycle.
fn walk(
    location_data: &YamlLocationData,
    root_schema: &Value,
    schema: &Value,
    instance: &Value,
    location: &Location,
    seen_refs: &mut HashSet<(Location, String)>,
    spans: &mut SecretSpans,
) {
    let reference = schema.get("$ref").and_then(Value::as_str);
    let ref_key = reference.map(|reference| (location.clone(), reference.to_string()));
    if let Some(key) = &ref_key
        && !seen_refs.insert(key.clone())
    {
        // Already on this recursion path at this same location: an alternation cycling back to
        // itself without consuming any of `instance`, not a secret leaf.
        return;
    }
    let schema = resolve_ref(root_schema, schema);

    if schema.get(SECRET_SCHEMA_KEY).and_then(Value::as_bool) == Some(true) {
        if let Some(span) = location_data.resolve_instance_span(location) {
            let text = &location_data.source_code[span.offset()..span.offset() + span.len()];
            if !is_bare_expansion(text) {
                spans.to_blank.push(SecretSpan {
                    start: span.offset(),
                    end: span.offset() + span.len(),
                });
            }
            spans.all_locations.push(SecretSpan {
                start: span.offset(),
                end: span.offset() + span.len(),
            });
        }
    } else if matches!(instance, Value::Object(_) | Value::Array(_))
        && shape_diverges(schema, instance)
    {
        // A YAML author's mistake — a mapping written as a one-item sequence, say — leaves
        // `instance`'s shape disagreeing with `schema`'s own, so there is no `properties` or
        // `items` lookup below that can walk into it: an object schema has no `items` for a
        // sequence to recurse through, and vice versa. `jsonschema` still serializes the whole
        // of `instance` at this location into its own "is not of type" message, so a secret
        // schema anywhere underneath has to blank this location's whole span rather than go
        // unrecorded.
        //
        // Restricted to an object or array `instance`: a scalar or `null` instance has no
        // contents of its own for a nested secret to hide inside, so there is nothing here that
        // blanking would protect. Blanking it anyway would hide a value that was never at risk —
        // a typo, or the name of an env var whose reference didn't even expand to a secret at
        // this path — and, for the empty value that resolves to a zero-length span, would splice
        // the placeholder into the middle of the key that precedes it.
        if schema_subtree_has_secret(root_schema, schema)
            && let Some(span) = location_data.resolve_instance_span(location)
            && !span.is_empty()
        {
            let text = &location_data.source_code[span.offset()..span.offset() + span.len()];
            if !is_bare_expansion(text) {
                spans.to_blank.push(SecretSpan {
                    start: span.offset(),
                    end: span.offset() + span.len(),
                });
            }
            spans.all_locations.push(SecretSpan {
                start: span.offset(),
                end: span.offset() + span.len(),
            });
        }
    } else {
        match instance {
            Value::Object(map) => {
                for (key, value) in map {
                    let Some(subschema) = subschema_for_key(schema, key) else {
                        continue;
                    };
                    walk(
                        location_data,
                        root_schema,
                        subschema,
                        value,
                        &location.join(key.as_str()),
                        seen_refs,
                        spans,
                    );
                }
            }
            Value::Array(items) => {
                if let Some(item_schema) = schema.get("items").filter(|value| value.is_object()) {
                    for (index, value) in items.iter().enumerate() {
                        walk(
                            location_data,
                            root_schema,
                            item_schema,
                            value,
                            &location.join(index),
                            seen_refs,
                            spans,
                        );
                    }
                }
            }
            _ => {}
        }

        // `oneOf`/`anyOf` cover both enum variant selection and `Option<T>`'s nullable wrapping.
        // Recursing into every alternative is safe without knowing which one matched: a
        // `properties`/`items` lookup above simply finds nothing for a key or index the instance
        // doesn't have.
        for keyword in ["oneOf", "anyOf"] {
            if let Some(alternatives) = schema.get(keyword).and_then(Value::as_array) {
                for alternative in alternatives {
                    walk(
                        location_data,
                        root_schema,
                        alternative,
                        instance,
                        location,
                        seen_refs,
                        spans,
                    );
                }
            }
        }
    }

    if let Some(key) = &ref_key {
        seen_refs.remove(key);
    }
}

/// Whether `path` — an error's `instance_path`, which hasn't resolved to a byte span at all —
/// names a value that lies under a schema location marked secret. The fallback for when
/// [`YamlLocationData::resolve_instance_span`] can't resolve `path`: with no span,
/// [`Redaction::is_secret`] has nothing recorded to check a message against, so this walks
/// `root_schema` directly along `path`'s segments instead of via a resolved location.
pub(crate) fn is_secret_schema_path(root_schema: &Value, path: &Location) -> bool {
    fn walk_segments(
        root_schema: &Value,
        schema: &Value,
        segments: std::vec::IntoIter<LocationSegment<'_>>,
        seen_refs: &mut HashSet<(usize, String)>,
    ) -> bool {
        // Keyed on the remaining segment count rather than the reference alone: consuming a
        // `Property`/`Index` segment is this function's equivalent of `walk` advancing to a new
        // `location`, so a recursive type re-entering the same `$ref` one segment further down
        // `path` (`/child/child/secret`) must not be mistaken for the `oneOf`/`anyOf` loop
        // cycling back to itself with no segment consumed at all.
        let reference = schema.get("$ref").and_then(Value::as_str);
        let ref_key = reference.map(|reference| (segments.as_slice().len(), reference.to_string()));
        if let Some(key) = &ref_key
            && !seen_refs.insert(key.clone())
        {
            // Already on this recursion path at this same position in `path`: an alternation
            // cycling back to itself without consuming a segment, not a secret leaf. Without
            // this guard a `$ref` cycling back through its own `oneOf`/`anyOf` (a schema
            // `schemars` emits for a recursive type) recurses forever, since the loop below
            // tries every alternative without consuming a path segment.
            return false;
        }
        let schema = resolve_ref(root_schema, schema);

        let found = schema.get(SECRET_SCHEMA_KEY).and_then(Value::as_bool) == Some(true)
            || {
                // `oneOf`/`anyOf` are alternative schemas for this same location, not a further step
                // down `path`; try each against the segments as they stand, mirroring `walk`'s
                // instance-based recursion.
                ["oneOf", "anyOf"].iter().any(|keyword| {
                    schema
                        .get(*keyword)
                        .and_then(Value::as_array)
                        .is_some_and(|alternatives| {
                            alternatives.iter().any(|alternative| {
                                walk_segments(root_schema, alternative, segments.clone(), seen_refs)
                            })
                        })
                })
            }
            || {
                let mut segments = segments;
                match segments.next() {
                    None => false,
                    Some(LocationSegment::Property(name)) => subschema_for_key(schema, &name)
                        .is_some_and(|subschema| {
                            walk_segments(root_schema, subschema, segments, seen_refs)
                        }),
                    Some(LocationSegment::Index(_)) => schema
                        .get("items")
                        .filter(|value| value.is_object())
                        .is_some_and(|items| {
                            walk_segments(root_schema, items, segments, seen_refs)
                        }),
                }
            };

        if let Some(key) = &ref_key {
            seen_refs.remove(key);
        }
        found
    }

    walk_segments(root_schema, root_schema, path.iter(), &mut HashSet::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A `Redacted<Struct>` blanks its whole span as one placeholder, so a nested field's own
    /// span — where a schema-validation error on that field points — falls inside the outer span
    /// rather than before or after it.
    fn redaction_with_one_secret_span(start: usize, end: usize, document_len: usize) -> Redaction {
        let mut redacted_source = String::new();
        redacted_source.push_str(&"x".repeat(start));
        redacted_source.push_str(PLACEHOLDER);
        redacted_source.push_str(&"x".repeat(document_len - end));
        Redaction {
            redacted_source: Arc::from(redacted_source),
            spans: vec![SecretSpan { start, end }],
            secret_locations: vec![SecretSpan { start, end }],
        }
    }

    #[test]
    fn map_span_inside_a_struct_secret_stays_within_the_redacted_document() {
        // `creds:` (a `Redacted<Struct>`) occupies bytes 10..30 of the original document; a
        // nested `port` field inside it, at 15..25, is where a validation error on that field
        // points.
        let redaction = redaction_with_one_secret_span(10, 30, 50);

        let mapped = redaction.map_span(SourceSpan::new(15.into(), 10));

        let redacted_len = redaction.redacted_source.len();
        assert!(
            mapped.offset() <= redacted_len && mapped.offset() + mapped.len() <= redacted_len,
            "span {mapped:?} must stay within the {redacted_len}-byte redacted document"
        );
        // The placeholder replaces bytes 10..30 with a 10-byte `[REDACTED]`, landing at 10..20.
        let placeholder_start = 10;
        let placeholder_end = placeholder_start + PLACEHOLDER.len();
        assert!(
            mapped.offset() >= placeholder_start
                && mapped.offset() + mapped.len() <= placeholder_end,
            "span {mapped:?} must land inside the placeholder at {placeholder_start}..{placeholder_end}"
        );
    }

    #[test]
    fn is_secret_catches_a_bare_expansion_that_spans_never_blanks() {
        // `spans` (what gets blanked out of the snippet) skips a bare `${env.NAME}` reference so
        // its variable name stays readable, but `secret_locations` (what `is_secret` checks)
        // must still cover it: the env var's expanded value can appear in a validation message.
        let redaction = Redaction {
            redacted_source: Arc::from("password: ${env.DB_PASS}"),
            spans: Vec::new(),
            secret_locations: vec![SecretSpan { start: 10, end: 25 }],
        };

        assert!(redaction.is_secret(SourceSpan::new(10.into(), 15)));
    }

    #[test]
    fn is_bare_expansion_recognizes_a_plain_env_reference() {
        assert!(is_bare_expansion("${env.DB_PASS}"));
    }

    #[test]
    fn is_bare_expansion_strips_surrounding_quotes() {
        assert!(is_bare_expansion(r#""${env.DB_PASS}""#));
        assert!(is_bare_expansion("'${env.DB_PASS}'"));
    }

    #[test]
    fn is_bare_expansion_rejects_a_fallback_default() {
        // `:-literal` puts a literal value inside the `${...}` token; it must be redacted like
        // any other literal secret, quoted or not.
        assert!(!is_bare_expansion("${env.DB_PASS:-hunter2}"));
        assert!(!is_bare_expansion(r#""${env.DB_PASS:-hunter2}""#));
    }

    #[test]
    fn is_bare_expansion_rejects_literal_and_mixed_text() {
        assert!(!is_bare_expansion("hunter2"));
        assert!(!is_bare_expansion("prefix-${env.DB_PASS}"));
    }

    #[test]
    fn is_bare_expansion_rejects_text_trailing_the_closing_brace() {
        // The first `}` closes the `${`; anything after it, including another `}`, is literal
        // text glued onto the reference rather than the reference standing alone.
        assert!(!is_bare_expansion("${env.DB_PASS}extra}"));
    }

    #[test]
    fn merge_spans_combines_overlapping_and_touching_ranges() {
        let merged = merge_spans(vec![
            SecretSpan { start: 20, end: 30 },
            SecretSpan { start: 0, end: 10 },
            // Overlaps the first span.
            SecretSpan { start: 25, end: 35 },
            // Exactly touches the second span's end.
            SecretSpan { start: 10, end: 15 },
        ]);

        let ranges: Vec<(usize, usize)> = merged.iter().map(|s| (s.start, s.end)).collect();
        assert_eq!(ranges, vec![(0, 15), (20, 35)]);
    }

    #[test]
    fn merge_spans_drops_empty_spans() {
        // An empty span marks a node that covers no text, so there is nothing to blank. Kept, it
        // would insert the placeholder against its neighbour instead of replacing anything.
        let merged = merge_spans(vec![
            SecretSpan { start: 10, end: 10 },
            SecretSpan { start: 20, end: 30 },
            SecretSpan { start: 0, end: 0 },
        ]);

        let ranges: Vec<(usize, usize)> = merged.iter().map(|s| (s.start, s.end)).collect();
        assert_eq!(ranges, vec![(20, 30)]);
    }

    #[test]
    fn is_secret_schema_path_finds_a_secret_nested_under_properties_and_items() {
        let schema = serde_json::json!({
            "type": "object",
            "properties": {
                "servers": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "properties": {
                            "password": { "type": "string", "x-apollo-secret": true },
                            "host": { "type": "string" },
                        },
                    },
                },
            },
        });

        let secret_path = Location::new().join("servers").join(0).join("password");
        assert!(is_secret_schema_path(&schema, &secret_path));

        let non_secret_path = Location::new().join("servers").join(0).join("host");
        assert!(!is_secret_schema_path(&schema, &non_secret_path));
    }

    #[test]
    fn is_secret_schema_path_finds_a_secret_behind_a_ref_and_one_of() {
        let schema = serde_json::json!({
            "$defs": {
                "Creds": {
                    "type": "object",
                    "properties": {
                        "token": { "type": "string", "x-apollo-secret": true },
                    },
                },
            },
            "type": "object",
            "properties": {
                "auth": {
                    "oneOf": [
                        { "$ref": "#/$defs/Creds" },
                        { "type": "null" },
                    ],
                },
            },
        });

        let path = Location::new().join("auth").join("token");
        assert!(is_secret_schema_path(&schema, &path));
    }

    #[test]
    fn is_secret_schema_path_does_not_overflow_on_a_ref_cycle_through_one_of() {
        /// Set in the child process this test spawns below, so that invocation takes the direct
        /// path instead of spawning a grandchild.
        const CHILD_ENV_VAR: &str = "SECRETS_REF_CYCLE_CHILD";

        if std::env::var_os(CHILD_ENV_VAR).is_some() {
            let schema = serde_json::json!({
                "$defs": { "W": { "anyOf": [ { "$ref": "#/$defs/W" }, { "type": "null" } ] } },
                "type": "object",
                "properties": { "w": { "$ref": "#/$defs/W" } },
            });
            let _ = is_secret_schema_path(&schema, &Location::new().join("w").join("inner"));
            return;
        }

        // A stack overflow aborts the whole process, which `#[should_panic]` cannot observe and
        // which would take every other test in this binary down with it if triggered here
        // directly. Re-running this same test in a subprocess isolates the crash to that
        // subprocess's own exit status.
        let exe = std::env::current_exe().expect("test binary has a path");
        let output = std::process::Command::new(exe)
            .arg("is_secret_schema_path_does_not_overflow_on_a_ref_cycle_through_one_of")
            .env(CHILD_ENV_VAR, "1")
            .output()
            .expect("failed to spawn the child process");

        assert!(
            output.status.success(),
            "a $ref cycling back through its own anyOf/oneOf must not overflow the stack; child \
             exited with {:?}; stderr was:\n{}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        );
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            stdout.contains("1 passed"),
            "expected the filter to select exactly the one test, to rule out a false green \
             from a filter that matched nothing; child stdout was:\n{stdout}"
        );
    }

    #[test]
    fn compute_does_not_panic_when_two_schema_alternatives_mark_the_same_field_secret() {
        // An untagged enum where both variants declare a secret field of the same name: `walk`
        // recurses into every `oneOf` alternative unconditionally, so the same document span gets
        // pushed twice. Without merging, `Redaction::compute`'s blanking loop walks backwards from
        // the second span into the first and panics slicing the source.
        let schema = serde_json::json!({
            "$defs": {
                "Secret": { "type": "string", "x-apollo-secret": true },
            },
            "type": "object",
            "properties": {
                "value": {
                    "oneOf": [
                        {
                            "type": "object",
                            "properties": { "secret": { "$ref": "#/$defs/Secret" } },
                        },
                        {
                            "type": "object",
                            "properties": { "secret": { "$ref": "#/$defs/Secret" } },
                        },
                    ],
                },
            },
        });
        let instance = serde_json::json!({ "value": { "secret": "hunter2" } });
        let location_data =
            YamlLocationData::parse("value:\n  secret: hunter2\n").expect("valid yaml");

        let redaction = Redaction::compute(&location_data, &schema, &instance);

        assert!(redaction.source_code().contains("[REDACTED]"));
        assert!(!redaction.source_code().contains("hunter2"));
    }
}
