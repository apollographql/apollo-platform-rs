use std::collections::HashSet;

use referencing::{Draft, Registry};
use serde_json::Value;

use crate::secrets::SecretSubtrees;

pub(crate) const BASE_URI: &str = "json-schema:///";

#[derive(Debug)]
pub(crate) enum BuildError {
    Registry(referencing::Error),
    DuplicateResourceId(String),
    DuplicateAnchor { uri: String, name: String },
}

impl std::fmt::Display for BuildError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Registry(error) => error.fmt(f),
            Self::DuplicateResourceId(uri) => write!(
                f,
                "two schemas resolve to the id '{uri}': each '$id' must name a distinct URI"
            ),
            Self::DuplicateAnchor { uri, name } => write!(
                f,
                "two schemas in '{uri}' claim the anchor '{name}': each anchor must name a \
                 distinct location"
            ),
        }
    }
}

pub(crate) fn build_registry(
    schema: &Value,
    draft: Draft,
) -> Result<Registry<'static>, BuildError> {
    let registry = prepare_registry(schema, draft)?;
    reject_ambiguous_references(&registry, draft)?;
    Ok(registry)
}

/// A schema registered for resolving its references, with the draft it is read under and the
/// redaction facts that depend on the schema alone.
pub(crate) struct SchemaIndex {
    registry: Registry<'static>,
    draft: Draft,
    secret_subtrees: SecretSubtrees,
}

impl SchemaIndex {
    pub(crate) fn new(schema: &Value, draft: Draft) -> Result<Self, BuildError> {
        let registry = build_registry(schema, draft)?;
        // The registry keeps its documents behind `Arc`s, so the node addresses this records stay
        // valid when the registry moves into the index.
        let secret_subtrees = SecretSubtrees::new(&root_resolver(&registry, draft));
        Ok(Self {
            registry,
            draft,
            secret_subtrees,
        })
    }

    pub(crate) fn secret_subtrees(&self) -> &SecretSubtrees {
        &self.secret_subtrees
    }

    pub(crate) fn registry(&self) -> &Registry<'static> {
        &self.registry
    }

    pub(crate) fn draft(&self) -> Draft {
        self.draft
    }

    pub(crate) fn resolver(&self) -> Resolver<'_> {
        root_resolver(&self.registry, self.draft)
    }
}

pub(crate) fn detect_draft(schema: &Value) -> Result<Draft, BuildError> {
    let draft = Draft::default().detect(schema);
    if draft != Draft::Unknown {
        return Ok(draft);
    }

    // Unknown identifies a custom meta-schema, not a usable validation draft. Resolve its
    // $schema chain before indexing and checking ambiguity under the effective draft.
    // Validator::draft() reports the configured default rather than this detected dialect.
    let registry = prepare_registry(schema, draft)?;
    let mut current = schema;
    let mut visited = HashSet::new();
    loop {
        let specification = current["$schema"]
            .as_str()
            .expect("Unknown draft has a custom $schema string");
        let uri = referencing::uri::from_str(specification.trim_end_matches('#'))
            .map_err(BuildError::Registry)?;
        if !visited.insert(uri.to_string()) {
            return Err(BuildError::Registry(
                referencing::Error::circular_metaschema(specification),
            ));
        }
        current = registry
            .resolver(uri)
            .lookup("")
            .map_err(BuildError::Registry)?
            .contents();
        let draft = Draft::default().detect(current);
        if draft != Draft::Unknown {
            return Ok(draft);
        }
    }
}

fn prepare_registry(schema: &Value, draft: Draft) -> Result<Registry<'static>, BuildError> {
    Registry::new()
        .draft(draft)
        .add(BASE_URI, draft.create_resource(schema.clone()))
        .and_then(|registry| registry.prepare())
        .map_err(BuildError::Registry)
}

/// The anchor names `node` declares, in the spelling the draft recognizes. Drafts before 2019-09
/// write an anchor as a fragment-only `$id`, which makes the node a resource too and so is already
/// covered by the id check.
fn anchor_names(draft: Draft, node: &Value) -> impl Iterator<Item = &str> {
    let keywords: &[&str] = match draft {
        Draft::Draft4 | Draft::Draft6 | Draft::Draft7 => &[],
        Draft::Draft201909 => &["$anchor"],
        _ => &["$anchor", "$dynamicAnchor"],
    };
    keywords
        .iter()
        .filter_map(|keyword| node.get(*keyword).and_then(Value::as_str))
}

#[derive(Default)]
struct Claimed {
    ids: HashSet<String>,
    anchors: HashSet<(String, String)>,
}

// Two resources can resolve to the same URI, and two anchors in one resource can share a name.
// Either way the reference selects one of them arbitrarily, and keywords on the loser -- including
// the annotation that marks a field secret -- are ignored. Refuse the schema rather than apply
// only the winner's keywords.
fn reject_ambiguous_references(registry: &Registry<'_>, draft: Draft) -> Result<(), BuildError> {
    fn walk<'a>(
        resolver: &Resolver<'a>,
        node: &'a Value,
        claimed: &mut Claimed,
    ) -> Result<(), BuildError> {
        // A subresource that cannot be entered is reported by the path that reads it.
        let Ok(resolver) = resolver.at(node) else {
            return Ok(());
        };
        let base_uri = || resolver.inner.base_uri().as_str().to_owned();
        if resolver.draft.create_resource_ref(node).id().is_some()
            && !claimed.ids.insert(base_uri())
        {
            return Err(BuildError::DuplicateResourceId(base_uri()));
        }
        // One node may spell the same name as both `$anchor` and `$dynamicAnchor`; that resolves
        // to a single location and loses nothing.
        let mut names: Vec<&str> = anchor_names(resolver.draft, node).collect();
        names.dedup();
        for name in names {
            if !claimed.anchors.insert((base_uri(), name.to_owned())) {
                return Err(BuildError::DuplicateAnchor {
                    uri: base_uri(),
                    name: name.to_owned(),
                });
            }
        }
        for subresource in resolver.draft.subresources_of(node) {
            walk(&resolver, subresource, claimed)?;
        }
        Ok(())
    }

    let resolver = root_resolver(registry, draft);
    walk(&resolver, root(&resolver), &mut Claimed::default())
}

// Keep the resolved node's scope: a fragment refers to its resource, which may have its own $id.
#[derive(Clone)]
pub(crate) struct Resolver<'a> {
    inner: referencing::Resolver<'a>,
    draft: Draft,
    node: &'a Value,
}

#[derive(Debug)]
pub(crate) enum ResolveError {
    Unresolved,
    Cycle,
}

impl<'a> Resolver<'a> {
    /// The URI that relative references beneath this node resolve against.
    pub(crate) fn base_uri(&self) -> String {
        self.inner.base_uri().as_str().to_owned()
    }

    fn at(&self, node: &'a Value) -> Result<Self, ResolveError> {
        // A lookup already entered its target's scope; applying a relative $id twice changes it.
        if std::ptr::eq(self.node, node) {
            return Ok(self.clone());
        }
        let draft = self.draft.detect(node);
        let inner = self
            .inner
            .in_subresource(draft.create_resource_ref(node))
            .map_err(|_| ResolveError::Unresolved)?;
        Ok(Self { inner, draft, node })
    }
}

pub(crate) fn root_resolver<'a>(registry: &'a Registry<'a>, draft: Draft) -> Resolver<'a> {
    let base_uri = referencing::uri::from_str(BASE_URI).expect("valid base URI");
    let inner = registry.resolver(base_uri);
    let node = inner.lookup("").expect("registered root").contents();
    let inner = inner
        .in_subresource(draft.create_resource_ref(node))
        .expect("registered root ID");
    Resolver { inner, draft, node }
}

pub(crate) fn root<'a>(resolver: &Resolver<'a>) -> &'a Value {
    resolver.node
}

/// Returns `Ok(None)` when the node has no reference, and `Err` when resolution fails.
fn follow_ref_once<'a>(
    resolver: &mut Resolver<'a>,
    schema: &'a Value,
) -> Result<Option<&'a Value>, ResolveError> {
    *resolver = resolver.at(schema)?;
    let Some(reference) = schema.get("$ref") else {
        return Ok(None);
    };
    let reference = reference.as_str().ok_or(ResolveError::Unresolved)?;
    let resolved = resolver
        .inner
        .lookup(reference)
        .map_err(|_| ResolveError::Unresolved)?;
    let (node, inner, draft) = resolved.into_inner();
    *resolver = Resolver { inner, draft, node };
    Ok(Some(node))
}

pub(crate) fn resolve_ref<'a>(
    resolver: &Resolver<'a>,
    schema: &'a Value,
) -> Result<(Resolver<'a>, &'a Value), ResolveError> {
    resolve_ref_with(resolver, schema, |_| ())
}

/// [`resolve_ref`], calling `inspect` on every node of the `$ref` chain, `schema` and the node the
/// chain ends at included. Sharing this walk keeps a caller that reads a keyword at each hop
/// looking at exactly the nodes the resolved type comes from.
///
/// # Errors
///
/// Fails when a reference cannot be resolved, or when the chain revisits a node and so describes
/// no type at all.
pub(crate) fn resolve_ref_with<'a>(
    resolver: &Resolver<'a>,
    mut schema: &'a Value,
    mut inspect: impl FnMut(&'a Value),
) -> Result<(Resolver<'a>, &'a Value), ResolveError> {
    let mut resolver = resolver.at(schema)?;
    // A schema holds finitely many nodes, so a chain continues forever only by revisiting one.
    // Nothing else bounds the walk: an acyclic chain is followed to its end however long it is.
    let mut seen: Vec<usize> = Vec::new();
    loop {
        let node = std::ptr::from_ref(schema) as usize;
        if seen.contains(&node) {
            return Err(ResolveError::Cycle);
        }
        inspect(schema);
        let Some(target) = follow_ref_once(&mut resolver, schema)? else {
            return Ok((resolver, schema));
        };
        seen.push(node);
        schema = target;
    }
}

/// The subschema that governs an object's `key`, checked in the order `properties`,
/// `additionalProperties`, `patternProperties`. A map keyed by anything other than a plain string
/// (an integer key, for instance) gets a `patternProperties` entry from `schemars` instead of
/// `additionalProperties`; a map schema names exactly one value type regardless of how many key
/// patterns select it, so the first entry covers every key without needing to match the pattern
/// itself. A boolean `additionalProperties` comes last: it has no annotations or types, but
/// `false` rules out a key nothing else describes.
pub(crate) fn subschema_for_key<'a>(schema: &'a Value, key: &str) -> Option<&'a Value> {
    let additional = schema.get("additionalProperties");
    schema
        .get("properties")
        .and_then(Value::as_object)
        .and_then(|properties| properties.get(key))
        .or_else(|| additional.filter(|value| value.is_object()))
        .or_else(|| {
            schema
                .get("patternProperties")
                .and_then(Value::as_object)
                .and_then(|patterns| patterns.values().next())
        })
        .or(additional)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reference_cycles_terminate_including_across_resources_and_uri_aliases() {
        for schema in [
            json!({"$ref": "#"}),
            json!({"$defs": {
                "A": {"$ref": "#/$defs/B"},
                "B": {"$ref": "#/$defs/A"}
            }, "$ref": "#/$defs/A"}),
            json!({"$id": "https://example.test/root", "$defs": {
                "A": {"$id": "a", "$ref": "b"},
                "B": {"$id": "b", "$ref": "https://example.test/root#/$defs/A"}
            }, "$ref": "a"}),
        ] {
            let registry = build_registry(&schema, Draft::Draft202012).unwrap();
            let resolver = root_resolver(&registry, Draft::Draft202012);
            // All forms of reference cycles must terminate with the same error.
            assert!(matches!(
                resolve_ref(&resolver, root(&resolver)),
                Err(ResolveError::Cycle)
            ));
        }
    }

    #[test]
    fn equal_reference_text_in_distinct_resource_scopes_is_not_a_cycle() {
        let schema = json!({
            "$id": "https://example.test/",
            "$defs": {
                "A": {"$id": "a/", "$ref": "next", "$defs": {
                    "Next": {"$id": "next", "$ref": "../b/"}
                }},
                "B": {"$id": "b/", "$ref": "next", "$defs": {
                    "Next": {"$id": "next", "type": "integer"}
                }}
            },
            "$ref": "a/"
        });
        let registry = build_registry(&schema, Draft::Draft202012).unwrap();
        let resolver = root_resolver(&registry, Draft::Draft202012);
        let (resolved, terminal) = resolve_ref(&resolver, root(&resolver)).unwrap();
        assert_eq!(terminal["type"], "integer");
        assert_eq!(
            resolved.inner.base_uri().as_str(),
            "https://example.test/b/next"
        );
    }

    #[test]
    fn distinguishes_missing_references_from_unconstrained_nodes() {
        let schema = json!({
            "$defs": { "Named": { "type": "string" } },
            "properties": {
                "present": { "$ref": "#/$defs/Named" },
                "missing": { "$ref": "#/$defs/Missing" },
                "plain": {}
            }
        });
        let registry = build_registry(&schema, Draft::Draft202012).unwrap();
        let resolver = root_resolver(&registry, Draft::Draft202012);
        let schema = root(&resolver);
        assert_eq!(
            follow_ref_once(&mut resolver.clone(), &schema["properties"]["present"]).unwrap(),
            Some(&json!({"type": "string"}))
        );
        assert!(follow_ref_once(&mut resolver.clone(), &schema["properties"]["missing"]).is_err());
        assert!(
            follow_ref_once(&mut resolver.clone(), &schema["properties"]["plain"])
                .unwrap()
                .is_none()
        );
    }
}
