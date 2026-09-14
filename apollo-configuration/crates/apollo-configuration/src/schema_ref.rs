//! Following a schema's `$ref` to the node it names, through `referencing`'s draft-aware
//! resolver.

use referencing::Registry;
use referencing::Resolver;
use serde_json::Value;

/// The URI every schema is registered under.
///
/// `apollo-configuration` schemas are self-contained documents with no real network location.
/// A fixed placeholder URI works as long as every [`Resolver`] agrees with [`build_registry`] on
/// it, which they always do: both live behind this module's functions.
const BASE_URI: &str = "json-schema:///";

/// Build a [`Registry`] holding `schema`, interpreted under `draft`.
///
/// `referencing::Registry` walks the whole document once, eagerly, discovering every
/// subresource's `$id` and `$anchor` regardless of how deeply it is nested. A [`Resolver`] built
/// from the result (see [`root_resolver`]) resolves a JSON Pointer, a named anchor, or another
/// subresource's `$id` the same way, through the single lookup call in [`follow_ref_once`].
///
/// # Errors
/// Returns an error if `schema` cannot be registered, such as an external `$ref` this crate has
/// no retriever for.
pub(crate) fn build_registry(
    schema: &Value,
    draft: jsonschema::Draft,
) -> Result<Registry, referencing::Error> {
    Registry::try_new(BASE_URI, draft.create_resource(schema.clone()))
}

/// [`build_registry`] over `schema`, under `draft` when the caller selected one and otherwise
/// the draft `schema`'s own `$schema` declares (defaulting to 2020-12), falling back to a
/// registry over an empty schema when `schema` cannot be registered.
///
/// The draft has to match the one the validator was built with. Which keyword makes a subschema
/// addressable is the draft's own choice -- draft 4 and 7 read a fragment-only `id`/`$id`,
/// 2019-09 onwards read `$anchor` -- so a registry built under a different draft than the
/// document is validated against misses anchors the validator resolves, and a secret behind one
/// of them reaches a diagnostic in clear text.
///
/// The empty schema resolves no `$ref` at all, so every caller here already treats an
/// unresolvable reference as "not found" rather than an error -- [`follow_ref_once`] does that
/// for a single hop, and callers building a whole-document registry inherit the same behavior
/// when the schema as a whole cannot be registered, such as an external `$ref` this crate has no
/// retriever for. `parse_yaml` builds its own validator from the same schema before reaching a
/// caller of this function, and surfaces that same failure as `ConfigError::InvalidSchema`, so on
/// that path this fallback is never observed; it exists for a caller working from a schema value
/// directly, such as a test.
pub(crate) fn registry_for(schema: &Value, draft: Option<jsonschema::Draft>) -> Registry {
    let draft = draft.unwrap_or_else(|| jsonschema::Draft::default().detect(schema));
    build_registry(schema, draft).unwrap_or_else(|_| {
        build_registry(&Value::Bool(true), draft).expect("an empty schema always registers")
    })
}

/// A [`Resolver`] rooted at `registry`'s own base URI, for resolving any `$ref` in the schema
/// [`build_registry`] built it from.
pub(crate) fn root_resolver(registry: &Registry) -> Resolver<'_> {
    registry
        .try_resolver(BASE_URI)
        // `build_registry` always registers the schema at this same fixed URI, so looking a
        // resolver up for it can never fail.
        .expect("the registry's own base URI always resolves")
}

/// Follow `schema`'s `$ref` by one hop, if it has one that resolves.
///
/// Returns `None` for an absent, non-string, or unresolved reference -- including an external
/// one `resolver` has no retriever for.
pub(crate) fn follow_ref_once<'a>(resolver: &Resolver<'a>, schema: &Value) -> Option<&'a Value> {
    schema
        .get("$ref")
        .and_then(Value::as_str)
        .and_then(|reference| resolver.lookup(reference).ok())
        .map(|resolved| resolved.contents())
}

/// The number of `$ref` hops [`resolve_ref`] follows before giving up. A chain longer than this
/// is a schema that refers to itself in a loop; the bound is what stops the walk following it
/// forever, and is far beyond any chain a real schema produces.
pub(crate) const MAX_REF_HOPS: usize = 32;

/// Follow `schema`'s references until one reaches a node that is not itself a reference, for at
/// most [`MAX_REF_HOPS`] hops.
///
/// A single hop would stop on a definition that is just another `$ref` -- which a hand-written
/// `JsonSchema` impl can produce -- and a caller reading `properties` off the result would find
/// none and record nothing, indistinguishable at runtime from there being no secret underneath.
///
/// Returns the last node reached when a reference is absent or unresolved, or when the hop limit
/// is reached.
pub(crate) fn resolve_ref<'a>(resolver: &Resolver<'a>, mut schema: &'a Value) -> &'a Value {
    for _ in 0..MAX_REF_HOPS {
        let Some(target) = follow_ref_once(resolver, schema) else {
            return schema;
        };
        schema = target;
    }
    schema
}

/// The schema `resolver` was built from.
pub(crate) fn root<'a>(resolver: &Resolver<'a>) -> &'a Value {
    resolver
        .lookup("")
        // `registry_for`/`build_registry` always register the schema at the resolver's own base
        // URI, so resolving the empty reference to find it again can never fail.
        .expect("resolver's own base URI always resolves")
        .contents()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn follows_a_pointer_ref() {
        let schema = json!({
            "$defs": { "Named": { "type": "string" } },
            "properties": { "value": { "$ref": "#/$defs/Named" } },
        });
        let registry = build_registry(&schema, jsonschema::Draft::Draft202012).expect("valid");
        let resolver = root_resolver(&registry);

        let value_ref = &schema["properties"]["value"];
        let resolved = follow_ref_once(&resolver, value_ref).expect("ref resolves");

        assert_eq!(resolved, &json!({ "type": "string" }));
    }

    #[test]
    fn returns_none_for_a_schema_with_no_ref() {
        let schema = json!({ "type": "string" });
        let registry = build_registry(&schema, jsonschema::Draft::Draft202012).expect("valid");
        let resolver = root_resolver(&registry);

        assert!(follow_ref_once(&resolver, &schema).is_none());
    }
}
