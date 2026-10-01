//! How each schema keyword relates to the document node its schema describes, and whether a
//! schema can mark anything secret.
//!
//! The secret walk follows a fixed set of keywords. Every other keyword is either known never to
//! apply a subschema to the document, or is unfollowed: a node whose schema carries an unfollowed
//! keyword that can reach a secret mark is redacted whole. A keyword added by a later draft or a
//! vendor is unfollowed until it is classified here, so it over-redacts one node instead of
//! printing a secret.

use std::collections::HashSet;

use apollo_redaction::SECRET_SCHEMA_KEY;
use serde_json::Value;

use crate::schema_ref::DynamicAnchors;
use crate::schema_ref::Resolver;
use crate::schema_ref::dynamic_targets;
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
    /// Not followed by the walk.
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

/// Whether an unfollowed keyword in `schema` can reach a secret mark.
pub(super) fn unfollowed_reaches_secret(
    resolver: &Resolver<'_>,
    schema: &Value,
    anchors: &DynamicAnchors,
) -> bool {
    let mut seen = HashSet::new();
    schema
        .as_object()
        .into_iter()
        .flatten()
        .any(|(keyword, value)| {
            classify(keyword, value) == Keyword::Unfollowed
                && mentions_secret(resolver, value, anchors, &mut seen)
        })
}

/// Whether anything `schema` applies, to the node it describes or beneath it, is marked secret.
/// A reference that cannot be resolved counts as secret.
///
/// Each referencing node is expanded at most once per call. A node seen again is either still
/// being expanded, a recursive schema rather than a secret leaf, or was expanded without finding a
/// secret, since finding one ends the search.
pub(super) fn reaches_secret<'a>(
    resolver: &Resolver<'a>,
    schema: &'a Value,
    anchors: &DynamicAnchors,
    seen: &mut HashSet<(usize, String)>,
) -> bool {
    if has_reference(schema)
        && !seen.insert((std::ptr::from_ref(schema) as usize, resolver.base_uri()))
    {
        return false;
    }
    let Ok(hops) = hops(resolver, schema) else {
        return true;
    };
    hops.iter().any(|(resolver, hop)| {
        is_marked(hop)
            || subschemas_of(hop, &[Keyword::Members, Keyword::InPlace])
                .any(|member| reaches_secret(resolver, member, anchors, seen))
            || match dynamic_targets(resolver, hop, anchors) {
                Ok(targets) => targets
                    .iter()
                    .any(|(resolver, target)| reaches_secret(resolver, target, anchors, seen)),
                Err(_) => true,
            }
            || hop
                .as_object()
                .into_iter()
                .flatten()
                .any(|(keyword, value)| {
                    classify(keyword, value) == Keyword::Unfollowed
                        && mentions_secret(resolver, value, anchors, seen)
                })
    })
}

/// [`reaches_secret`] for a value whose structure is unknown: every object in it may be a schema,
/// so every value is searched, `$defs` and assertion values included.
///
/// Each object is entered as a scope before anything beneath it is searched, so a reference
/// resolves against every `$id` between it and `resolver`'s node, as the validator reads it. A
/// scope that cannot be entered could send a reference beneath it anywhere, so it counts as
/// secret.
fn mentions_secret<'a>(
    resolver: &Resolver<'a>,
    value: &'a Value,
    anchors: &DynamicAnchors,
    seen: &mut HashSet<(usize, String)>,
) -> bool {
    match value {
        Value::Object(entries) => {
            let Ok(resolver) = resolver.at(value) else {
                return true;
            };
            is_marked(value)
                || (has_reference(value) && reaches_secret(&resolver, value, anchors, seen))
                || entries
                    .values()
                    .any(|member| mentions_secret(&resolver, member, anchors, seen))
        }
        Value::Array(elements) => elements
            .iter()
            .any(|member| mentions_secret(resolver, member, anchors, seen)),
        _ => false,
    }
}
