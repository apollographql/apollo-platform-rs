use std::collections::HashSet;

use referencing::{Draft, Registry};
use serde_json::Value;

pub(crate) const BASE_URI: &str = "json-schema:///";

#[derive(Debug)]
pub(crate) enum BuildError {
    Registry(referencing::Error),
    DuplicateResourceId(String),
}

impl std::fmt::Display for BuildError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Registry(error) => error.fmt(f),
            Self::DuplicateResourceId(uri) => write!(
                f,
                "two schemas resolve to the id '{uri}': each '$id' must name a distinct URI"
            ),
        }
    }
}

pub(crate) fn build_registry(
    schema: &Value,
    draft: Draft,
) -> Result<Registry<'static>, BuildError> {
    let registry = Registry::new()
        .draft(draft)
        .add(BASE_URI, draft.create_resource(schema.clone()))
        .and_then(|registry| registry.prepare())
        .map_err(BuildError::Registry)?;
    reject_duplicate_ids(&registry, draft)?;
    Ok(registry)
}

// Two resources can resolve to the same URI, and which one a reference then selects is arbitrary.
// Keywords on the loser are read from neither, so refuse the schema rather than apply half of it.
fn reject_duplicate_ids(registry: &Registry<'_>, draft: Draft) -> Result<(), BuildError> {
    fn walk<'a>(
        resolver: &Resolver<'a>,
        node: &'a Value,
        seen: &mut HashSet<String>,
    ) -> Result<(), BuildError> {
        // A subresource that cannot be entered is reported by the path that reads it.
        let Ok(resolver) = resolver.at(node) else {
            return Ok(());
        };
        if resolver.draft.create_resource_ref(node).id().is_some() {
            let uri = resolver.inner.base_uri().as_str().to_owned();
            if !seen.insert(uri.clone()) {
                return Err(BuildError::DuplicateResourceId(uri));
            }
        }
        for subresource in resolver.draft.subresources_of(node) {
            walk(&resolver, subresource, seen)?;
        }
        Ok(())
    }

    let resolver = root_resolver(registry, draft);
    walk(&resolver, root(&resolver), &mut HashSet::new())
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
pub(crate) fn follow_ref_once<'a>(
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
    ref_chain(resolver, schema)
        .last()
        .expect("chain includes its starting node")
}

/// Visits every node, including the terminal schema and siblings of each `$ref`.
/// A repeated resolution state or failed lookup ends the chain with an error.
pub(crate) fn ref_chain<'a>(
    resolver: &Resolver<'a>,
    schema: &'a Value,
) -> impl Iterator<Item = Result<(Resolver<'a>, &'a Value), ResolveError>> {
    let mut next = Some(resolver.at(schema));
    let mut seen = HashSet::new();
    std::iter::from_fn(move || {
        let resolver = match next.take()? {
            Ok(resolver) => resolver,
            Err(error) => return Some(Err(error)),
        };
        let node = resolver.node;
        if node.get("$ref").is_none() {
            return Some(Ok((resolver, node)));
        }
        // Node identity distinguishes equal schemas in different locations; the base and
        // draft distinguish interpretations of the same node. Upstream also consults dynamic
        // scope when a plain $ref targets a dynamic anchor. Its oldest matching scope wins,
        // so keep only the oldest occurrence of each URI to bound cyclic scope histories.
        let mut scopes: Vec<_> = resolver.inner.dynamic_scope().iter().cloned().collect();
        scopes.reverse();
        let mut unique_scopes = HashSet::new();
        scopes.retain(|uri| unique_scopes.insert(uri.clone()));
        let state = (
            std::ptr::from_ref(resolver.node),
            resolver.inner.base_uri(),
            resolver.draft,
            scopes,
        );
        if !seen.insert(state) {
            return Some(Err(ResolveError::Cycle));
        }
        let mut following = resolver.clone();
        next = match follow_ref_once(&mut following, node) {
            Ok(Some(_)) => Some(Ok(following)),
            Ok(None) => None,
            Err(error) => Some(Err(error)),
        };
        Some(Ok((resolver, node)))
    })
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
            // Bound the test itself so losing cycle detection fails instead of hanging.
            assert!(matches!(
                ref_chain(&resolver, root(&resolver)).take(20).last(),
                Some(Err(ResolveError::Cycle))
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
