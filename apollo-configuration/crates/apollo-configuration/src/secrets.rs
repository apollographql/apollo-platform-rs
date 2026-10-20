//! Finds the configuration values a `Redacted<T>` field owns, and builds a copy of the document
//! with those values blanked out for attaching to a diagnostic.
//!
//! `Redacted<T>` only exists once a value has been deserialized into a typed struct. Schema
//! validation runs earlier than that, directly on the untyped [`serde_json::Value`], so at that
//! point there is no `Redacted<T>` to ask. [`apollo_redaction::SECRET_SCHEMA_KEY`] is how the
//! schema itself carries the answer forward: this module walks the generated schema next to the
//! parsed document, and treats every value whose schema is annotated as secret.
//!
//! The document drives that walk, not the JSON instance. Finding secrets needs a node's shape, to
//! know whether to descend into it, and its span, to record it -- never a value. The marked YAML
//! tree carries both, and exists from the moment the document parses, so the same walk serves
//! every diagnostic including the ones raised before a JSON instance could be built at all.

mod keywords;
#[cfg(any(test, feature = "__check-secret-facts"))]
pub(crate) mod oracle;
mod subtrees;

use std::collections::HashSet;
use std::ops::Deref;
use std::sync::Arc;
use std::sync::OnceLock;

use crate::schema_ref::Resolver;
use jsonschema::paths::Location;
use jsonschema::paths::LocationSegment;
use miette::SourceSpan;
use saphyr::MarkedYamlOwned;
use saphyr::ScalarOwned;
use saphyr::YamlDataOwned;
use serde_json::Value;

use crate::YamlLocationData;
use crate::schema_ref;
use crate::schema_ref::SchemaIndex;
use crate::schema_ref::dynamic_targets;
use keywords::Keyword;
#[cfg(feature = "__check-secret-facts")]
pub(crate) use keywords::groups as keyword_groups;
use subtrees::NodeFacts;
pub(crate) use subtrees::SecretSubtrees;

/// What a secret value is replaced by in a diagnostic's copy of the document. Fixed-width
/// replacement isn't needed: [`Redaction::map_span`] recomputes every other span against the
/// resulting text rather than assuming byte lengths are preserved.
const PLACEHOLDER: &str = "[REDACTED]";

/// A byte range in the original document holding a value that must not reach a diagnostic.
struct SecretSpan {
    start: usize,
    end: usize,
}

/// Secret locations include bare expansion references, whose variable names stay visible.
struct SecretSpans {
    to_blank: Vec<SecretSpan>,
    all_locations: Vec<SecretSpan>,
}

/// One blanked region: where it was in the original document, and how many bytes stand in its
/// place in the redacted copy. The replacement is not a fixed width -- a secret spanning several
/// lines keeps its newlines, so the two documents stay line for line -- so the length is recorded
/// rather than assumed.
struct Blanked {
    start: usize,
    end: usize,
    replacement: usize,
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
    spans: Vec<Blanked>,
    // Every secret value's span, including a bare `${env.NAME}` reference that `spans` leaves
    // out so its variable name stays visible in the snippet. `is_secret` must still catch those:
    // a schema-validation error can embed the env var's expanded value in its own message even
    // though the snippet next to it never shows it. Merged the same way as `spans`, for the same
    // reason.
    secret_locations: Vec<SecretSpan>,
    schema: Arc<SchemaIndex>,
}

/// Sort `spans` by `start` and merge any that overlap or touch, so the result is a strictly
/// increasing sequence of disjoint ranges. Two schema alternatives that both mark the same
/// document location secret each push their own `SecretSpan` for it; without merging, the
/// blanking loop in [`Redaction::new`] would walk backwards from a later span into an earlier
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

/// A [`Redaction`] computed the first time something reads it. A document that parses cleanly
/// never needs one.
pub(crate) struct LazyRedaction<'d> {
    location_data: &'d YamlLocationData,
    schema: Arc<SchemaIndex>,
    redaction: OnceLock<Redaction>,
}

impl Deref for LazyRedaction<'_> {
    type Target = Redaction;

    fn deref(&self) -> &Redaction {
        self.redaction
            .get_or_init(|| Redaction::new(self.location_data, Arc::clone(&self.schema)))
    }
}

impl Redaction {
    pub(crate) fn lazy(
        location_data: &YamlLocationData,
        schema: Arc<SchemaIndex>,
    ) -> LazyRedaction<'_> {
        LazyRedaction {
            location_data,
            schema,
            redaction: OnceLock::new(),
        }
    }

    #[cfg(test)]
    pub(crate) fn compute(location_data: &YamlLocationData, schema: &Value) -> Self {
        let draft = jsonschema::Draft::default().detect(schema);
        let index = SchemaIndex::new(schema, draft).expect("valid test schema");
        Self::new(location_data, Arc::new(index))
    }

    pub(crate) fn new(location_data: &YamlLocationData, schema: Arc<SchemaIndex>) -> Self {
        let resolver = schema.resolver();
        let root = schema_ref::root(&resolver);

        let mut collected = SecretSpans {
            to_blank: Vec::new(),
            all_locations: Vec::new(),
        };
        let mut seen_refs = HashSet::new();
        let cx = WalkContext {
            location_data,
            index: &schema,
        };
        walk(
            &cx,
            &resolver,
            root,
            &location_data.marked_yaml,
            0,
            &mut seen_refs,
            &mut collected,
        );
        follow_aliases(location_data, &mut collected);
        let SecretSpans {
            to_blank,
            all_locations,
        } = collected;
        let spans = merge_spans(to_blank);
        let secret_locations = merge_spans(all_locations);

        let source = &location_data.source_code;
        let mut redacted_source = String::with_capacity(source.len());
        let mut blanked = Vec::with_capacity(spans.len());
        let mut cursor = 0;
        for span in &spans {
            redacted_source.push_str(&source[cursor..span.start]);
            let replacement_start = redacted_source.len();
            redacted_source.push_str(PLACEHOLDER);
            // A secret written as a block scalar covers several lines. Collapsing them all into
            // the one-line placeholder would shorten the document, and every line reported after
            // the secret would name a line the reader does not have. The newlines carry no part of
            // the value, so keeping them costs nothing and keeps the copy line for line.
            for _ in 0..source[span.start..span.end].matches('\n').count() {
                redacted_source.push('\n');
            }
            blanked.push(Blanked {
                start: span.start,
                end: span.end,
                replacement: redacted_source.len() - replacement_start,
            });
            cursor = span.end;
        }
        redacted_source.push_str(&source[cursor..]);

        Self {
            redacted_source: Arc::from(redacted_source),
            spans: blanked,
            secret_locations,
            schema,
        }
    }

    /// Checks secret annotations when an instance path has no YAML span, including injected values.
    pub(crate) fn is_secret_schema_path(&self, path: &Location) -> bool {
        walk_segments_from_root(&self.schema, path)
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
                shifted += span.replacement;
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
                let span_end_in_redacted = span_start_in_redacted + span.replacement;
                return shifted.clamp(span_start_in_redacted, span_end_in_redacted);
            }
        }
        shifted
    }
}

/// A single `${kind.NAME}` reference contains no literal secret. Keep its name readable,
/// but redact unprefixed references, fallback text and values mixed with literal text.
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
    close == inner.len() - 1 && inner[..close].contains('.') && !inner[..close].contains(":-")
}

/// Whether `schema`, or any schema nested anywhere inside it, is marked secret.
pub(crate) fn marks_a_secret(schema: &Value) -> bool {
    match schema {
        Value::Object(object) => keywords::is_marked(schema) || object.values().any(marks_a_secret),
        Value::Array(items) => items.iter().any(marks_a_secret),
        _ => false,
    }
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

/// The subschemas that govern an object's `key`: its `properties` entry, every
/// `patternProperties` entry and, when `properties` does not name the key,
/// `additionalProperties`. Patterns are not matched against the key, so a key can be governed by
/// more schemas than a validator would apply, which only ever redacts more. A key that is not a
/// string (`None`) could be read as any name, so every `properties` entry governs it.
///
/// `unevaluatedProperties` is included even when another schema names the key: whether a key
/// counts as evaluated depends on sibling schemas.
fn subschemas_for_key<'a>(schema: &'a Value, key: Option<&str>) -> impl Iterator<Item = &'a Value> {
    let properties = schema.get("properties").and_then(Value::as_object);
    let named: Vec<&Value> = match key {
        Some(key) => properties
            .and_then(|properties| properties.get(key))
            .into_iter()
            .collect(),
        None => properties
            .into_iter()
            .flat_map(|properties| properties.values())
            .collect(),
    };
    let unnamed = key.is_none() || named.is_empty();
    named
        .into_iter()
        .chain(
            schema
                .get("patternProperties")
                .and_then(Value::as_object)
                .into_iter()
                .flat_map(|patterns| patterns.values()),
        )
        .chain(schema.get("additionalProperties").filter(|_| unnamed))
        .chain(schema.get("unevaluatedProperties"))
        .filter(|subschema| subschema.is_object())
}

/// The precomputed facts for a schema node the walk reached. Indexing classifies every node the
/// walk can reach; a node it missed is treated as holding a secret.
fn facts(index: &SchemaIndex, resolver: &Resolver<'_>, schema: &Value) -> NodeFacts {
    let facts = index.secret_subtrees().get(resolver, schema);
    debug_assert!(
        facts.is_some(),
        "the document walk reached a schema node that indexing did not classify"
    );
    facts.unwrap_or(NodeFacts {
        container_holds_secret: true,
        unfollowed_reaches_secret: true,
    })
}

/// Whether the document node `schema` describes must be redacted as a whole: `schema` marks it
/// secret, or applies it through a keyword the walk does not follow and that can reach a secret.
fn redacts_whole(index: &SchemaIndex, resolver: &Resolver<'_>, schema: &Value) -> bool {
    keywords::is_marked(schema) || facts(index, resolver, schema).unfollowed_reaches_secret
}

/// Record `node`'s span as holding a secret. A bare `${env.NAME}` reference is left out of
/// `to_blank`, so the variable's name stays readable in the snippet -- the document never held
/// the resolved value -- but is still recorded in `all_locations`, because a message built after
/// expansion can quote what it expanded to.
fn record_secret(
    location_data: &YamlLocationData,
    node: &MarkedYamlOwned,
    spans: &mut SecretSpans,
) {
    record_secret_span(
        location_data,
        location_data.to_miette_span(node.span),
        spans,
    );
}

fn record_secret_span(location_data: &YamlLocationData, raw: SourceSpan, spans: &mut SecretSpans) {
    let start = raw.offset();
    // saphyr ends a flow collection's span before its closing bracket, which would leave the
    // bracket after the placeholder. The scan may only extend saphyr's span, so a mistake in it can
    // hide too much but never too little.
    let raw_end = raw.offset() + raw.len();
    let end = flow_collection_end(&location_data.source_code, start)
        .filter(|&end| end >= raw_end)
        .unwrap_or(raw_end);

    // A node's span runs to the start of the next token, so a block or folded scalar's takes the
    // newlines after it along too. Replacing those with the single-line placeholder would delete
    // lines from the redacted copy, and every line and column reported after the secret would name
    // the wrong line. The trailing whitespace is not part of the value and does not need hiding, so
    // leaving it in place keeps the two documents line for line.
    let text = &location_data.source_code[start..end];
    let span = SecretSpan {
        start,
        end: start + text.trim_end().len(),
    };

    if !is_bare_expansion(&location_data.source_code[span.start..span.end]) {
        spans.to_blank.push(SecretSpan { ..span });
    }
    spans.all_locations.push(span);
}

/// The byte just past the bracket that closes a flow collection (`{...}` or `[...]`) opening at
/// `start`, or `None` if `start` doesn't open one or it is never closed.
///
/// Brackets inside quoted scalars, verbatim tags and comments are skipped. A plain scalar cannot
/// contain a flow indicator, so every other bracket opens or closes a nested collection.
fn flow_collection_end(source: &str, start: usize) -> Option<usize> {
    if !matches!(source.as_bytes().get(start), Some(b'{' | b'[')) {
        return None;
    }
    let mut depth = 0usize;
    let mut previous = b' ';
    let mut chars = source[start..].char_indices();
    while let Some((offset, char)) = chars.next() {
        // A quote, tag or `#` only has its meaning at the start of a token.
        let token_start = matches!(
            previous,
            b' ' | b'\t' | b'\n' | b'\r' | b'{' | b'[' | b',' | b':'
        );
        match char {
            '{' | '[' => depth += 1,
            '}' | ']' => {
                depth -= 1;
                if depth == 0 {
                    return Some(start + offset + 1);
                }
            }
            // A value may follow `:` directly only after a quoted or flow key, as in `{"a":'b'}`.
            // After a plain key, as in `{a:'b}`, the `:` and quote are part of the plain scalar.
            ':' if matches!(previous, b'\'' | b'"' | b'}' | b']') => {}
            ':' => {
                previous = b'a';
                continue;
            }
            '\'' | '"' if token_start => {
                let mut escaped = false;
                while let Some((_, quoted)) = chars.next() {
                    match quoted {
                        '\\' if char == '"' && !escaped => escaped = true,
                        // `''` is a single quote written inside a single-quoted scalar.
                        '\'' if char == '\''
                            && chars.clone().next().is_some_and(|(_, next)| next == '\'') =>
                        {
                            chars.next();
                        }
                        quoted if quoted == char && !escaped => break,
                        _ => escaped = false,
                    }
                }
            }
            '!' if token_start && source[start + offset + 1..].starts_with('<') => {
                chars.by_ref().find(|(_, tag)| *tag == '>');
            }
            '#' if matches!(previous, b' ' | b'\t' | b'\n' | b'\r') => {
                chars.by_ref().find(|(_, comment)| *comment == '\n');
                previous = b'\n';
                continue;
            }
            _ => {}
        }
        previous = u8::try_from(char).unwrap_or(b'a');
    }
    None
}

/// A secret alias also makes its source secret. Container aliases retain their children's
/// source spans, so mark their reference spans separately for diagnostics on the container.
fn follow_aliases(location_data: &YamlLocationData, spans: &mut SecretSpans) {
    let aliases: Vec<_> = location_data
        .aliases
        .iter()
        .map(|alias| {
            (
                location_data.to_miette_span(alias.span),
                location_data.to_miette_span(alias.anchor),
            )
        })
        .collect();
    let mut followed = HashSet::new();
    loop {
        let mut changed = false;
        for (index, (alias, anchor)) in aliases.iter().enumerate() {
            if !followed.contains(&index)
                && spans.all_locations.iter().any(|secret| {
                    secret.start <= alias.offset() && alias.offset() + alias.len() <= secret.end
                })
            {
                followed.insert(index);
                record_secret_span(location_data, *anchor, spans);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }

    // Classifying an alias to a partly secret container must not blank its public children.
    followed.clear();
    loop {
        let mut changed = false;
        for (index, (alias, anchor)) in aliases.iter().enumerate() {
            if !followed.contains(&index)
                && spans.all_locations.iter().any(|secret| {
                    secret.start < anchor.offset() + anchor.len() && anchor.offset() < secret.end
                })
            {
                followed.insert(index);
                spans.all_locations.push(SecretSpan {
                    start: alias.offset(),
                    end: alias.offset() + alias.len(),
                });
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
}

/// The subschemas governing element `index` of a sequence: its own entry in `prefixItems` if there
/// is one, otherwise `items`, which covers everything past the fixed prefix, and
/// `unevaluatedItems`, whose reach depends on sibling schemas.
fn subschemas_for_index(schema: &Value, index: usize) -> impl Iterator<Item = &Value> {
    schema
        .get("prefixItems")
        .and_then(Value::as_array)
        .and_then(|prefix| prefix.get(index))
        .or_else(|| schema.get("items"))
        .into_iter()
        .chain(schema.get("unevaluatedItems"))
        .filter(|subschema| subschema.is_object())
}

/// The subschemas `schema` applies to every value of a list or map, as opposed to a struct's
/// named `properties`.
fn collection_value_subschemas(schema: &Value) -> impl Iterator<Item = &Value> {
    let prefix_items = schema
        .get("prefixItems")
        .and_then(Value::as_array)
        .into_iter()
        .flatten();
    let pattern_properties = schema
        .get("patternProperties")
        .and_then(Value::as_object)
        .into_iter()
        .flat_map(|patterns| patterns.values());
    [
        "items",
        "unevaluatedItems",
        "additionalProperties",
        "unevaluatedProperties",
    ]
    .into_iter()
    .filter_map(|keyword| schema.get(keyword))
    .chain(prefix_items)
    .chain(pattern_properties)
    .filter(|subschema| subschema.is_object())
}

/// Whether `schema` describes a mapping, and whether it describes a sequence. A schema that
/// describes neither expresses its shape through in-place subschemas instead, which [`walk`]
/// recurses into separately.
fn container_shapes(schema: &Value) -> (bool, bool) {
    let mapping = schema.get("properties").is_some()
        || schema
            .get("additionalProperties")
            .is_some_and(Value::is_object)
        || schema.get("patternProperties").is_some()
        || schema
            .get("unevaluatedProperties")
            .is_some_and(Value::is_object);
    let sequence = schema.get("items").is_some_and(Value::is_object)
        || schema.get("prefixItems").is_some_and(Value::is_array)
        || schema.get("unevaluatedItems").is_some_and(Value::is_object);
    (mapping, sequence)
}

/// The `anyOf` and `oneOf` alternatives of `schema` that only describe a list or map, when another
/// alternative of the same keyword accepts `scalar`.
///
/// `scalar` then most likely belongs to that other alternative, as with `#[serde(untagged)] enum
/// { One(String), Many(Vec<Redacted<String>>) }`, so it is not walked as one of the collection's
/// values. An alternative accepts `scalar` when its `type` names a scalar type and, if it lists
/// values with `enum` or `const`, `scalar` is one of them: a unit enum beside a list of secrets
/// accepts only its variant names. An alternative without a `type` counts as neither, so it is
/// still walked.
fn collections_beside_a_scalar<'a>(
    resolver: &Resolver<'a>,
    schema: &'a Value,
    scalar: &Value,
) -> Vec<&'a Value> {
    let hops_any = |alternative: &'a Value, test: &dyn Fn(&Value) -> bool| {
        keywords::hops(resolver, alternative)
            .is_ok_and(|hops| hops.iter().any(|(_, hop)| test(hop)))
    };
    let describes_collection = |hop: &Value| container_shapes(hop) != (false, false);
    let accepts_scalar = |hop: &Value| {
        let names_scalar = |name: &Value| {
            matches!(
                name.as_str(),
                Some("string" | "number" | "integer" | "boolean")
            )
        };
        let types = match hop.get("type") {
            Some(Value::Array(names)) => names.iter().any(names_scalar),
            Some(name) => names_scalar(name),
            None => false,
        };
        let listed = hop
            .get("enum")
            .and_then(Value::as_array)
            .is_none_or(|values| values.contains(scalar))
            && hop.get("const").is_none_or(|value| value == scalar);
        types && listed && container_shapes(hop) == (false, false)
    };
    ["anyOf", "oneOf"]
        .into_iter()
        .filter_map(|keyword| schema.get(keyword).and_then(Value::as_array))
        .filter(|alternatives| {
            alternatives
                .iter()
                .any(|alternative| hops_any(alternative, &accepts_scalar))
        })
        .flatten()
        .filter(|alternative| hops_any(alternative, &describes_collection))
        .collect()
}

/// `node`'s value as JSON, when it is a scalar other than null.
///
/// A scalar whose tag doesn't match its text, such as `!!int off`, loads as `BadValue` with no
/// value, so its text as written stands in for it.
fn scalar_value(location_data: &YamlLocationData, node: &MarkedYamlOwned) -> Option<Value> {
    match &node.data {
        YamlDataOwned::Value(ScalarOwned::String(text))
        | YamlDataOwned::Representation(text, _, _) => Some(Value::String(text.clone())),
        YamlDataOwned::Value(ScalarOwned::Integer(number)) => Some((*number).into()),
        YamlDataOwned::Value(ScalarOwned::Boolean(boolean)) => Some((*boolean).into()),
        YamlDataOwned::Value(ScalarOwned::FloatingPoint(number)) => {
            serde_json::Number::from_f64(number.0).map(Value::Number)
        }
        YamlDataOwned::Tagged(_, inner) => scalar_value(location_data, inner),
        YamlDataOwned::BadValue => {
            let span = location_data.to_miette_span(node.span);
            let text = location_data
                .source_code
                .get(span.offset()..span.offset() + span.len())?;
            Some(Value::String(text.trim_end().to_owned()))
        }
        _ => None,
    }
}

/// What [`walk`] reads for one document: the document itself, and the indexed schema.
struct WalkContext<'d> {
    location_data: &'d YamlLocationData,
    index: &'d SchemaIndex,
}

/// Records secret spans before expansion or deserialization can fail.
/// `seen_refs` tracks referencing schema nodes at each document depth so recursive types can
/// still descend.
fn walk<'a>(
    cx: &WalkContext<'_>,
    resolver: &Resolver<'a>,
    schema: &'a Value,
    node: &MarkedYamlOwned,
    depth: usize,
    seen_refs: &mut HashSet<(usize, usize)>,
    spans: &mut SecretSpans,
) {
    let ref_key =
        keywords::has_reference(schema).then(|| (depth, std::ptr::from_ref(schema) as usize));
    if let Some(key) = &ref_key
        && !seen_refs.insert(*key)
    {
        // Already on this recursion path at this same depth: an alternation cycling back to itself
        // without descending into the document, not a secret leaf.
        return;
    }
    match keywords::hops(resolver, schema) {
        Ok(hops)
            if !hops
                .iter()
                .any(|(resolver, hop)| redacts_whole(cx.index, resolver, hop)) =>
        {
            for (resolver, hop) in &hops {
                walk_hop(cx, resolver, hop, node, depth, seen_refs, spans);
            }
        }
        _ => record_secret(cx.location_data, node, spans),
    }
    if let Some(key) = &ref_key {
        seen_refs.remove(key);
    }
}

/// Walk `node` against one schema of a `$ref` chain. Every schema in the chain applies to the
/// node, as `allOf` members do.
fn walk_hop<'a>(
    cx: &WalkContext<'_>,
    resolver: &Resolver<'a>,
    schema: &'a Value,
    node: &MarkedYamlOwned,
    depth: usize,
    seen_refs: &mut HashSet<(usize, usize)>,
    spans: &mut SecretSpans,
) {
    let (describes_mapping, describes_sequence) = container_shapes(schema);
    // A container with the wrong shape needs full redaction if its schema contains a secret.
    let holds_secret = || facts(cx.index, resolver, schema).container_holds_secret;
    if let Some(mapping) = node.data.as_mapping() {
        if describes_mapping {
            for (key, value) in mapping {
                // A key that is not a string is rejected before any schema validation, with its
                // value in the snippet.
                for subschema in subschemas_for_key(schema, key.data.as_str()) {
                    walk(cx, resolver, subschema, value, depth + 1, seen_refs, spans);
                }
            }
        } else if describes_sequence && holds_secret() {
            record_secret(cx.location_data, node, spans);
        }
    } else if let Some(sequence) = node.data.as_sequence() {
        if describes_sequence {
            for (index, value) in sequence.iter().enumerate() {
                for subschema in subschemas_for_index(schema, index) {
                    walk(cx, resolver, subschema, value, depth + 1, seen_refs, spans);
                }
            }
        } else if describes_mapping && holds_secret() {
            record_secret(cx.location_data, node, spans);
        }
    } else if !node.data.is_null() {
        // A scalar written where only a list or map is expected is most likely one of its values,
        // so it is walked as one. A struct's named fields are not: the scalar cannot be their
        // value. Where an `anyOf` or `oneOf` alternative accepts this scalar, by its type and any
        // values it lists, the alternatives that only describe a collection are skipped below
        // instead.
        for subschema in collection_value_subschemas(schema) {
            walk(cx, resolver, subschema, node, depth, seen_refs, spans);
        }
    }

    // In-place subschemas and dynamic references describe this same node rather than a step down
    // the document. Walking every branch is safe without knowing which applies -- an `if` that
    // fails, a `oneOf` alternative that doesn't match, a dynamic anchor outside the scope taken:
    // the descent above simply finds nothing for a key the document doesn't have.
    let Ok(targets) = dynamic_targets(resolver, schema, cx.index.anchors()) else {
        record_secret(cx.location_data, node, spans);
        return;
    };
    let skipped = scalar_value(cx.location_data, node)
        .map(|scalar| collections_beside_a_scalar(resolver, schema, &scalar))
        .unwrap_or_default();
    for subschema in keywords::subschemas_of(schema, &[Keyword::InPlace]) {
        if skipped.iter().any(|&other| std::ptr::eq(other, subschema)) {
            continue;
        }
        walk(cx, resolver, subschema, node, depth, seen_refs, spans);
    }
    for (resolver, target) in &targets {
        walk(cx, resolver, target, node, depth, seen_refs, spans);
    }
}

/// [`Redaction::is_secret_schema_path`], mirroring [`walk`] along `path` instead of a document.
fn walk_segments_from_root(index: &SchemaIndex, path: &Location) -> bool {
    fn walk_segments<'a>(
        index: &SchemaIndex,
        resolver: &Resolver<'a>,
        schema: &'a Value,
        segments: std::vec::IntoIter<LocationSegment<'_>>,
        seen_refs: &mut HashSet<(usize, usize)>,
    ) -> bool {
        // Re-entering a schema after consuming a path segment is valid recursion.
        let ref_key = keywords::has_reference(schema).then(|| {
            (
                segments.as_slice().len(),
                std::ptr::from_ref(schema) as usize,
            )
        });
        if let Some(key) = &ref_key
            && !seen_refs.insert(*key)
        {
            return false;
        }
        let Ok(hops) = keywords::hops(resolver, schema) else {
            return true;
        };
        let found = hops.iter().any(|(resolver, hop)| {
            let mut walk = |resolver: &Resolver<'a>, subschema: &'a Value, segments| {
                walk_segments(index, resolver, subschema, segments, seen_refs)
            };
            redacts_whole(index, resolver, hop)
                || keywords::subschemas_of(hop, &[Keyword::InPlace])
                    .any(|subschema| walk(resolver, subschema, segments.clone()))
                || match dynamic_targets(resolver, hop, index.anchors()) {
                    Ok(targets) => targets
                        .iter()
                        .any(|(resolver, target)| walk(resolver, target, segments.clone())),
                    Err(_) => true,
                }
                || {
                    let mut segments = segments.clone();
                    match segments.next() {
                        None => false,
                        Some(LocationSegment::Property(name)) => {
                            subschemas_for_key(hop, Some(&name))
                                .any(|subschema| walk(resolver, subschema, segments.clone()))
                        }
                        Some(LocationSegment::Index(position)) => {
                            subschemas_for_index(hop, position)
                                .any(|subschema| walk(resolver, subschema, segments.clone()))
                        }
                    }
                }
        });

        if let Some(key) = &ref_key {
            seen_refs.remove(key);
        }
        found
    }

    let resolver = index.resolver();
    let root = schema_ref::root(&resolver);
    walk_segments(index, &resolver, root, path.iter(), &mut HashSet::new())
}

/// Render strings, numbers, and booleans as text; return `None` for other JSON values.
pub(crate) fn json_scalar_as_text(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(value) => Some(value.to_string()),
        Value::Null | Value::Object(_) | Value::Array(_) => None,
    }
}

/// Whether `message` contains a nonempty string leaf from the injected value at `location`.
///
/// Also checks number and boolean leaves when the schema marks `location` secret. Null and
/// empty strings are ignored. Matching uses literal substrings, so short values can match
/// unrelated message text.
///
/// Replace the entire message on a match; replacing short substrings can corrupt unrelated words.
pub(crate) fn injected_message_quotes_value(
    redaction: &Redaction,
    location: &Location,
    message: &str,
    raw_value: Option<&Value>,
) -> bool {
    fn walk(value: &Value, message: &str, scalars: bool) -> bool {
        match value {
            Value::String(text) => !text.is_empty() && message.contains(text.as_str()),
            Value::Array(items) => items.iter().any(|item| walk(item, message, scalars)),
            Value::Object(map) => map.values().any(|item| walk(item, message, scalars)),
            Value::Number(_) | Value::Bool(_) => {
                scalars && json_scalar_as_text(value).is_some_and(|text| message.contains(&text))
            }
            Value::Null => false,
        }
    }

    let scalars = redaction.is_secret_schema_path(location);
    raw_value.is_some_and(|value| walk(value, message, scalars))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema_ref::resolve_ref;
    use apollo_redaction::SECRET_SCHEMA_KEY;
    use indoc::indoc;
    use serde_json::json;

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
            spans: vec![Blanked {
                start,
                end,
                replacement: PLACEHOLDER.len(),
            }],
            secret_locations: vec![SecretSpan { start, end }],
            schema: Arc::new(
                SchemaIndex::new(&json!({}), jsonschema::Draft::default())
                    .expect("valid test schema"),
            ),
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
            schema: Arc::new(
                SchemaIndex::new(&json!({}), jsonschema::Draft::default())
                    .expect("valid test schema"),
            ),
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

    fn no_secrets() -> Value {
        Value::Object(Default::default())
    }

    fn redaction_for(schema: &Value) -> Redaction {
        Redaction::compute(&YamlLocationData::empty(), schema)
    }

    /// A document container with the wrong shape for its schema is redacted whole when the schema
    /// beneath it holds a secret, including when the same index is reused.
    #[test]
    fn container_shape_mismatches_stay_redacted_when_reusing_the_index() {
        let secret_object = json!({
            "type": "object",
            "properties": {"password": {"type": "string", "x-apollo-secret": true}}
        });
        let with_value = |value: Value, defs: Value| {
            json!({
                "$id": "https://example.test/root/",
                "$defs": defs,
                "properties": {"value": value, "list": {"type": "array", "items": value}}
            })
        };
        let schemas = [
            with_value(secret_object.clone(), json!({})),
            with_value(
                json!({"$ref": "#/$defs/Value"}),
                json!({"Value": secret_object.clone()}),
            ),
            // Recursive: the secret sits beside a reference back to its own definition.
            with_value(
                json!({"$ref": "#/$defs/Node"}),
                json!({"Node": {
                    "type": "object",
                    "properties": {
                        "password": {"type": "string", "x-apollo-secret": true},
                        "child": {"$ref": "#/$defs/Node"}
                    }
                }}),
            ),
            // The inner reference resolves against the nested `$id`, not the root.
            with_value(
                json!({"$ref": "value/"}),
                json!({"Value": {
                    "$id": "value/",
                    "$defs": {"Secret": secret_object.clone()},
                    "$ref": "#/$defs/Secret"
                }}),
            ),
        ];
        for schema in schemas {
            let index = Arc::new(
                SchemaIndex::new(&schema, jsonschema::Draft::Draft202012).expect("valid schema"),
            );
            for text in [
                "value: [private-literal]\n",
                "list: {password: private-literal}\n",
            ] {
                let document = YamlLocationData::parse(text).expect("valid YAML");
                let first = Redaction::new(&document, Arc::clone(&index));
                let second = Redaction::new(&document, Arc::clone(&index));
                assert!(
                    !first.source_code().contains("private-literal"),
                    "{schema}: {}",
                    first.source_code()
                );
                assert_eq!(first.source_code(), second.source_code());
            }
        }
    }

    #[test]
    fn cyclic_references_remain_secret_and_intermediate_annotations_are_preserved() {
        for schema in [
            serde_json::json!({"$ref": "#"}),
            serde_json::json!({"$defs": {
                "A": {"$ref": "#/$defs/B"},
                "B": {"$ref": "#/$defs/A"}
            }, "$ref": "#/$defs/A"}),
            serde_json::json!({"$defs": {
                "A": {"x-apollo-secret": true, "$ref": "#/$defs/B"},
                "B": {"type": "integer"}
            }, "$ref": "#/$defs/A"}),
        ] {
            assert!(redaction_for(&schema).is_secret_schema_path(&Location::new()));
        }
    }

    fn quotes(message: &str, value: &Value) -> bool {
        injected_message_quotes_value(
            &redaction_for(&no_secrets()),
            &Location::new(),
            message,
            Some(value),
        )
    }

    #[test]
    fn a_short_injected_value_does_not_shred_the_message() {
        let message = "must be a well-formed service name";
        assert!(quotes(message, &json!("e")));
        assert!(quotes(message, &json!("se")));
    }

    #[test]
    fn an_injected_value_equal_to_the_placeholder_is_still_caught() {
        assert!(quotes("failed to parse value", &json!("value")));
    }

    #[test]
    fn a_string_nested_in_an_injected_value_is_found() {
        let nested = json!({ "credentials": { "password": "hunter2" } });
        assert!(quotes("got hunter2", &nested));

        assert!(quotes("saw a-token-value", &json!(["a-token-value"])));
    }

    #[test]
    fn a_message_that_quotes_nothing_is_kept() {
        assert!(!quotes(
            "must be a well-formed service name",
            &json!("https://example.test/")
        ));
        assert!(!injected_message_quotes_value(
            &redaction_for(&no_secrets()),
            &Location::new(),
            "anything at all",
            None
        ));
        assert!(!quotes("anything", &json!("")));
    }

    #[test]
    fn a_number_counts_only_for_a_field_the_schema_marks_secret() {
        let message = "account 987654321 is not allowed";
        assert!(!quotes(message, &json!(987654321u64)));

        let secret_schema = json!({
            "properties": { "account": { SECRET_SCHEMA_KEY: true } }
        });
        assert!(injected_message_quotes_value(
            &redaction_for(&secret_schema),
            &Location::new().join("account"),
            message,
            Some(&json!(987654321u64))
        ));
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

        let redaction = redaction_for(&schema);

        let secret_path = Location::new().join("servers").join(0).join("password");
        assert!(redaction.is_secret_schema_path(&secret_path));

        let non_secret_path = Location::new().join("servers").join(0).join("host");
        assert!(!redaction.is_secret_schema_path(&non_secret_path));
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
        assert!(redaction_for(&schema).is_secret_schema_path(&path));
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
            let _ = redaction_for(&schema)
                .is_secret_schema_path(&Location::new().join("w").join("inner"));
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

    /// Injected values carry no document span, so their messages rely on the schema path alone;
    /// it must reach secrets the way the document walk does.
    #[test]
    fn is_secret_schema_path_follows_conditionals_dynamic_references_and_unfollowed_keywords() {
        let secret = json!({"type": "string", "x-apollo-secret": true});
        let schema = json!({
            "$defs": {"Token": {"$dynamicAnchor": "token", "allOf": [secret]}},
            "properties": {
                "conditional": {"if": true, "then": {"properties": {"token": secret}}},
                "dynamic": {"properties": {"token": {"$dynamicRef": "#token"}}},
                "negated": {"not": {"properties": {"token": secret}}},
                "public": {"properties": {"token": {"type": "string"}}}
            }
        });
        let redaction = redaction_for(&schema);
        let path = |field: &str| Location::new().join(field).join("token");

        assert!(redaction.is_secret_schema_path(&path("conditional")));
        assert!(redaction.is_secret_schema_path(&path("dynamic")));
        assert!(redaction.is_secret_schema_path(&path("negated")));
        assert!(redaction.is_secret_schema_path(&Location::new().join("negated")));
        assert!(!redaction.is_secret_schema_path(&path("public")));
    }

    /// The path check resolves a relative reference against every `$id` between it and the root,
    /// as the document walk does: `target` read from a nested resource is secret, and read from
    /// the outer base is the public decoy.
    #[test]
    fn is_secret_schema_path_resolves_references_in_their_nested_scope() {
        let nested = |id: &str| json!({"$id": id, "allOf": [{"$ref": "target"}]});
        let secret = json!({"type": "string", SECRET_SCHEMA_KEY: true});
        let schema = json!({
            "$id": "https://example.test/",
            "$defs": {
                "Decoy": {"$id": "target", "type": "string"},
                "Followed": {"$id": "followed/target", "allOf": [secret]},
                "Negated": {"$id": "negated/target", "allOf": [secret]}
            },
            "properties": {
                "followed": {"properties": {"token": nested("followed/")}},
                "negated": {"not": {"properties": {"token": nested("negated/")}}},
                "outer": {"properties": {"token": {"$ref": "target"}}}
            }
        });
        let redaction = redaction_for(&schema);
        let path = |field: &str| Location::new().join(field).join("token");

        assert!(redaction.is_secret_schema_path(&path("followed")));
        assert!(redaction.is_secret_schema_path(&path("negated")));
        assert!(!redaction.is_secret_schema_path(&path("outer")));
    }

    /// From draft 2019-09 on, keywords beside `$ref` apply alongside the referenced schema.
    #[test]
    fn a_secret_beside_a_ref_is_redacted() {
        let schema = json!({
            "$defs": {"Base": {"properties": {"port": {"type": "integer"}}}},
            "properties": {"value": {
                "$ref": "#/$defs/Base",
                "properties": {"token": {"type": "string", "x-apollo-secret": true}}
            }}
        });
        let location_data = YamlLocationData::parse(indoc! {"
            value: {token: hunter2, port: visible}
        "})
        .expect("valid yaml");

        let redaction = Redaction::compute(&location_data, &schema);

        assert!(!redaction.source_code().contains("hunter2"));
        assert!(redaction.source_code().contains("visible"));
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
        let location_data = YamlLocationData::parse(indoc! {"
            value:
              secret: hunter2
        "})
        .expect("valid yaml");

        let redaction = Redaction::compute(&location_data, &schema);

        assert!(redaction.source_code().contains("[REDACTED]"));
        assert!(!redaction.source_code().contains("hunter2"));
    }

    #[test]
    fn secret_behind_a_definitions_ref_is_redacted() {
        // Draft 7 -- what `SchemaSettings::draft07()` generates -- writes definitions under
        // `definitions` and points `$ref` at `#/definitions/Name`, not `#/$defs/Name`.
        let schema = serde_json::json!({
            "definitions": {
                "Secret": { "type": "string", "x-apollo-secret": true },
            },
            "type": "object",
            "properties": {
                "value": { "$ref": "#/definitions/Secret" },
            },
        });
        let location_data = YamlLocationData::parse(indoc! {"
            value: hunter2
        "})
        .expect("valid yaml");

        let redaction = Redaction::compute(&location_data, &schema);

        assert!(redaction.source_code().contains("[REDACTED]"));
        assert!(!redaction.source_code().contains("hunter2"));
    }

    #[test]
    fn secret_behind_a_defs_ref_is_redacted() {
        // Cover the 2020-12 dialect alongside draft 7.
        let schema = serde_json::json!({
            "$defs": {
                "Secret": { "type": "string", "x-apollo-secret": true },
            },
            "type": "object",
            "properties": {
                "value": { "$ref": "#/$defs/Secret" },
            },
        });
        let location_data = YamlLocationData::parse(indoc! {"
            value: hunter2
        "})
        .expect("valid yaml");

        let redaction = Redaction::compute(&location_data, &schema);

        assert!(redaction.source_code().contains("[REDACTED]"));
        assert!(!redaction.source_code().contains("hunter2"));
    }

    #[test]
    fn secret_behind_a_bare_root_ref_is_redacted() {
        let schema = serde_json::json!({
            "type": "object",
            "properties": {
                "secret": { "type": "string", "x-apollo-secret": true },
                "next": { "$ref": "#" },
            },
        });
        let location_data = YamlLocationData::parse(indoc! {"
            next:
              secret: hunter2
        "})
        .expect("valid yaml");

        let redaction = Redaction::compute(&location_data, &schema);

        assert!(redaction.source_code().contains("[REDACTED]"));
        assert!(!redaction.source_code().contains("hunter2"));
    }

    #[test]
    fn secret_two_definitions_hops_deep_is_redacted() {
        let schema = serde_json::json!({
            "definitions": {
                "Secret": { "type": "string", "x-apollo-secret": true },
                "Outer": {
                    "type": "object",
                    "properties": { "inner": { "$ref": "#/definitions/Secret" } },
                },
            },
            "type": "object",
            "properties": {
                "value": { "$ref": "#/definitions/Outer" },
            },
        });
        let location_data = YamlLocationData::parse(indoc! {"
            value:
              inner: hunter2
        "})
        .expect("valid yaml");

        let redaction = Redaction::compute(&location_data, &schema);

        assert!(redaction.source_code().contains("[REDACTED]"));
        assert!(!redaction.source_code().contains("hunter2"));
    }

    #[test]
    fn secret_two_defs_hops_deep_is_redacted() {
        let schema = serde_json::json!({
            "$defs": {
                "Secret": { "type": "string", "x-apollo-secret": true },
                "Outer": {
                    "type": "object",
                    "properties": { "inner": { "$ref": "#/$defs/Secret" } },
                },
            },
            "type": "object",
            "properties": {
                "value": { "$ref": "#/$defs/Outer" },
            },
        });
        let location_data = YamlLocationData::parse(indoc! {"
            value:
              inner: hunter2
        "})
        .expect("valid yaml");

        let redaction = Redaction::compute(&location_data, &schema);

        assert!(redaction.source_code().contains("[REDACTED]"));
        assert!(!redaction.source_code().contains("hunter2"));
    }

    #[test]
    fn secrets_under_both_definitions_and_defs_are_redacted_in_one_schema() {
        // Both definition maps can appear in the same schema.
        let schema = serde_json::json!({
            "definitions": {
                "Old": { "type": "string", "x-apollo-secret": true },
            },
            "$defs": {
                "New": { "type": "string", "x-apollo-secret": true },
            },
            "type": "object",
            "properties": {
                "old_style": { "$ref": "#/definitions/Old" },
                "new_style": { "$ref": "#/$defs/New" },
            },
        });
        let location_data = YamlLocationData::parse(indoc! {"
            old_style: hunter2
            new_style: hunter3
        "})
        .expect("valid yaml");

        let redaction = Redaction::compute(&location_data, &schema);

        assert!(!redaction.source_code().contains("hunter2"));
        assert!(!redaction.source_code().contains("hunter3"));
    }

    #[test]
    fn secret_reached_through_a_ref_naming_a_subschemas_id_is_redacted() {
        let schema = serde_json::json!({
            "$defs": {
                "Secret": {
                    "$id": "https://apollo-configuration.test/schemas/secret",
                    "type": "string",
                    "x-apollo-secret": true,
                },
            },
            "type": "object",
            "properties": {
                "value": { "$ref": "https://apollo-configuration.test/schemas/secret" },
            },
        });
        let location_data = YamlLocationData::parse(indoc! {"
            value: hunter2
        "})
        .expect("valid yaml");

        let redaction = Redaction::compute(&location_data, &schema);

        assert!(redaction.source_code().contains("[REDACTED]"));
        assert!(!redaction.source_code().contains("hunter2"));
    }

    #[test]
    fn secret_reached_through_a_named_anchor_is_redacted() {
        let schema = serde_json::json!({
            "$defs": {
                "Secret": {
                    "$anchor": "Secret",
                    "type": "string",
                    "x-apollo-secret": true,
                },
            },
            "type": "object",
            "properties": {
                "value": { "$ref": "#Secret" },
            },
        });
        let location_data = YamlLocationData::parse(indoc! {"
            value: hunter2
        "})
        .expect("valid yaml");

        let redaction = Redaction::compute(&location_data, &schema);

        assert!(redaction.source_code().contains("[REDACTED]"));
        assert!(!redaction.source_code().contains("hunter2"));
    }

    #[test]
    fn secret_reached_through_a_draft4_legacy_id_anchor_is_redacted() {
        let schema = serde_json::json!({
            "$schema": "http://json-schema.org/draft-04/schema#",
            "definitions": {
                "Secret": {
                    "id": "#Secret",
                    "type": "string",
                    "x-apollo-secret": true,
                },
            },
            "type": "object",
            "properties": {
                "value": { "$ref": "#Secret" },
            },
        });
        let location_data = YamlLocationData::parse(indoc! {"
            value: hunter2
        "})
        .expect("valid yaml");

        let redaction = Redaction::compute(&location_data, &schema);

        assert!(redaction.source_code().contains("[REDACTED]"));
        assert!(!redaction.source_code().contains("hunter2"));
    }

    #[test]
    fn a_self_referential_definitions_ref_terminates_instead_of_looping_forever() {
        let schema = serde_json::json!({
            "definitions": {
                "Loop": { "$ref": "#/definitions/Loop" },
            },
        });
        let registry = crate::schema_ref::build_registry(&schema, jsonschema::Draft::default())
            .expect("valid test schema");
        let resolver = crate::schema_ref::root_resolver(&registry, jsonschema::Draft::default());
        let loop_ref = crate::schema_ref::root(&resolver)
            .pointer("/definitions/Loop")
            .expect("present in the schema above");

        let resolved = resolve_ref(&resolver, loop_ref);

        assert!(matches!(resolved, Err(schema_ref::ResolveError::Cycle)));
    }

    /// Only the node a long chain of `$ref` hops ends at says whether the value is secret, so the
    /// walk has to reach it: stopping short would either print a secret or redact a plain value.
    #[test]
    fn a_long_ref_chain_is_followed_to_the_node_that_declares_the_secret() {
        const HOPS: usize = 64;

        fn chain(
            prefix: &str,
            terminal: serde_json::Value,
        ) -> serde_json::Map<String, serde_json::Value> {
            let mut defs = serde_json::Map::new();
            for hop in 0..HOPS {
                defs.insert(
                    format!("{prefix}{hop}"),
                    serde_json::json!({ "$ref": format!("#/$defs/{prefix}{}", hop + 1) }),
                );
            }
            defs.insert(format!("{prefix}{HOPS}"), terminal);
            defs
        }

        let mut defs = chain(
            "Secret",
            serde_json::json!({ "type": "string", "x-apollo-secret": true }),
        );
        defs.extend(chain("Plain", serde_json::json!({ "type": "string" })));

        let schema = serde_json::json!({
            "type": "object",
            "properties": {
                "secret": { "$ref": "#/$defs/Secret0" },
                "plain": { "$ref": "#/$defs/Plain0" },
            },
            "$defs": defs,
        });
        let location_data = YamlLocationData::parse(indoc! {"
            secret: hunter2
            plain: visible
        "})
        .expect("valid yaml");

        let redaction = Redaction::compute(&location_data, &schema);

        assert!(redaction.source_code().contains("[REDACTED]"));
        assert!(!redaction.source_code().contains("hunter2"));
        assert!(redaction.source_code().contains("visible"));
    }

    #[test]
    fn a_ref_to_a_missing_definition_redacts_the_value() {
        let schema = serde_json::json!({
            "definitions": {
                "Secret": { "type": "string", "x-apollo-secret": true },
            },
            "type": "object",
            "properties": {
                "value": { "$ref": "#/definitions/Missing" },
            },
        });
        let location_data = YamlLocationData::parse(indoc! {"
            value: hunter2
        "})
        .expect("valid yaml");

        let redaction = Redaction::compute(&location_data, &schema);

        assert!(!redaction.source_code().contains("hunter2"));
        assert!(redaction.source_code().contains("[REDACTED]"));
    }
}
