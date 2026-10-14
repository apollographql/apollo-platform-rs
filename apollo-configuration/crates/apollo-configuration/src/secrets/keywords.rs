//! How each schema keyword relates to the document node its schema describes.
//!
//! The secret walk follows a fixed set of keywords. Every other keyword is either known never to
//! apply a subschema to the document, or is unfollowed: a node whose schema carries an unfollowed
//! keyword that can reach a secret mark is redacted whole. A keyword added by a later draft or a
//! vendor is unfollowed until it is classified here, so it over-redacts one node instead of
//! printing a secret.

use apollo_redaction::SECRET_SCHEMA_KEY;
use serde_json::Value;

use crate::schema_ref::Resolver;
use crate::schema_ref::resolve_ref_with;

/// How a keyword in a schema object applies to the document node the schema describes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Keyword {
    /// Applies subschemas to the node's entries or elements.
    Members,
    /// Applies subschemas to the node itself.
    InPlace,
    /// Applies the schema it references to the node itself.
    Reference,
    /// Applies no subschema to the document: an assertion, annotation, identifier or a store of
    /// definitions that apply only when referenced.
    Inert,
    /// Not followed by the walk. A node whose schema can reach a secret through it is redacted
    /// whole. Any keyword [`classify`] doesn't name falls into this group.
    Unfollowed,
}

const MEMBERS: &[&str] = &[
    "properties",
    "patternProperties",
    "additionalProperties",
    "unevaluatedProperties",
    "items",
    "prefixItems",
    "unevaluatedItems",
];

const IN_PLACE: &[&str] = &[
    "allOf",
    "anyOf",
    "oneOf",
    "if",
    "then",
    "else",
    "dependentSchemas",
    "dependencies",
];

const REFERENCES: &[&str] = &["$ref", "$dynamicRef", "$recursiveRef"];

/// Keywords that never apply a subschema to the document. `$defs` and `definitions` hold schemas
/// that apply only where something references them.
///
/// This says nothing about the messages a validator builds from them. Several, such as `minItems`
/// and `uniqueItems`, make `jsonschema` serialize the whole container it rejected, secrets and
/// all. Those messages are scrubbed separately, when a label merely encloses a secret.
const INERT: &[&str] = &[
    SECRET_SCHEMA_KEY,
    "$schema",
    "$id",
    "id",
    "$anchor",
    "$dynamicAnchor",
    "$recursiveAnchor",
    "$vocabulary",
    "$comment",
    "$defs",
    "definitions",
    "title",
    "description",
    "default",
    "examples",
    "deprecated",
    "readOnly",
    "writeOnly",
    "type",
    "enum",
    "const",
    "multipleOf",
    "maximum",
    "exclusiveMaximum",
    "minimum",
    "exclusiveMinimum",
    "maxLength",
    "minLength",
    "pattern",
    "maxItems",
    "minItems",
    "uniqueItems",
    "maxContains",
    "minContains",
    "maxProperties",
    "minProperties",
    "required",
    "dependentRequired",
    "format",
    "contentEncoding",
    "contentMediaType",
];

/// The keywords [`classify`] names, by group. Any other keyword is unfollowed.
#[cfg(feature = "__check-secret-facts")]
pub(crate) fn groups() -> [(&'static str, &'static [&'static str]); 4] {
    [
        ("MEMBERS", MEMBERS),
        ("IN_PLACE", IN_PLACE),
        ("REFERENCES", REFERENCES),
        ("INERT", INERT),
    ]
}

pub(super) fn classify(keyword: &str, value: &Value) -> Keyword {
    // A tuple-form `items` (drafts before 2020-12) positions its schemas differently.
    if keyword == "items" && value.is_array() {
        Keyword::Unfollowed
    } else if MEMBERS.contains(&keyword) {
        Keyword::Members
    } else if IN_PLACE.contains(&keyword) {
        Keyword::InPlace
    } else if REFERENCES.contains(&keyword) {
        Keyword::Reference
    } else if INERT.contains(&keyword) {
        Keyword::Inert
    } else {
        Keyword::Unfollowed
    }
}

/// The subschemas a [`Keyword::Members`] or [`Keyword::InPlace`] keyword holds. Boolean schemas
/// are left out: they mark nothing secret.
fn subschemas<'a>(keyword: &str, value: &'a Value) -> impl Iterator<Item = &'a Value> {
    let members: Box<dyn Iterator<Item = &'a Value>> = match (keyword, value) {
        (
            "properties" | "patternProperties" | "dependentSchemas" | "dependencies",
            Value::Object(entries),
        ) => Box::new(entries.values()),
        ("allOf" | "anyOf" | "oneOf" | "prefixItems", Value::Array(elements)) => {
            Box::new(elements.iter())
        }
        _ => Box::new(std::iter::once(value)),
    };
    members.filter(|member| member.is_object())
}

/// Every subschema `schema` holds under a keyword of one of `kinds`.
pub(super) fn subschemas_of<'a>(
    schema: &'a Value,
    kinds: &[Keyword],
) -> impl Iterator<Item = &'a Value> {
    schema
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(keyword, value)| kinds.contains(&classify(keyword, value)))
        .flat_map(|(keyword, value)| subschemas(keyword, value))
}

pub(super) fn has_reference(schema: &Value) -> bool {
    REFERENCES
        .iter()
        .any(|keyword| schema.get(*keyword).is_some())
}

pub(super) fn is_marked(schema: &Value) -> bool {
    schema.get(SECRET_SCHEMA_KEY).and_then(Value::as_bool) == Some(true)
}

/// Every schema in `schema`'s `$ref` chain, each with a resolver scoped to it.
///
/// # Errors
///
/// Fails when the chain cannot be resolved or cycles without describing a type.
pub(super) fn hops<'a>(
    resolver: &Resolver<'a>,
    schema: &'a Value,
) -> Result<Vec<(Resolver<'a>, &'a Value)>, crate::schema_ref::ResolveError> {
    let mut hops = Vec::new();
    resolve_ref_with(resolver, schema, |resolver, hop| {
        hops.push((resolver.clone(), hop));
    })?;
    Ok(hops)
}
