//! A search per schema node that recomputes [`SecretSubtrees`]' facts independently, to check them.
//!
//! Every schema index built by this crate's unit tests, and by its integration tests when
//! `__check-secret-facts` is on, is checked against it. It is slow: each node searches its whole
//! subtree again. It reuses the keyword helpers and reference resolution, but not the traversal of
//! the one-pass graph in `subtrees.rs`, so it has to keep its own search for a mistake in that
//! traversal to show up as a mismatch.

use std::collections::HashSet;

use serde_json::Value;

use super::container_shapes;
use super::keywords;
use super::keywords::Keyword;
use super::subtrees::NodeFacts;
use super::subtrees::NodeKey;
use super::subtrees::SecretSubtrees;
use super::subtrees::node_key;
use crate::schema_ref;
use crate::schema_ref::DynamicAnchors;
use crate::schema_ref::Resolver;
use crate::schema_ref::dynamic_targets;

/// Panics unless `subtrees` holds the facts this search computes for every node the document walk
/// can reach.
pub(crate) fn assert_matches(
    subtrees: &SecretSubtrees,
    resolver: &Resolver<'_>,
    anchors: &DynamicAnchors,
) {
    let mut classified = HashSet::new();
    let mut pending = vec![(resolver.clone(), schema_ref::root(resolver))];
    while let Some((resolver, schema)) = pending.pop() {
        let Ok(hops) = keywords::hops(&resolver, schema) else {
            continue;
        };
        for (resolver, hop) in hops {
            if !classified.insert(node_key(&resolver, hop)) {
                continue;
            }
            assert_eq!(
                subtrees.get(&resolver, hop),
                Some(facts_of(&resolver, hop, anchors)),
                "facts for the schema node {hop} under {}",
                resolver.base_uri()
            );
            pending.extend(
                keywords::subschemas_of(hop, &[Keyword::Members, Keyword::InPlace])
                    .map(|subschema| (resolver.clone(), subschema)),
            );
            pending.extend(
                dynamic_targets(&resolver, hop, anchors)
                    .into_iter()
                    .flatten(),
            );
        }
    }
}

fn facts_of(resolver: &Resolver<'_>, schema: &Value, anchors: &DynamicAnchors) -> NodeFacts {
    let is_container = container_shapes(schema) != (false, false);
    NodeFacts {
        container_holds_secret: is_container
            && reaches_secret(resolver, schema, anchors, &mut HashSet::new()),
        unfollowed_reaches_secret: unfollowed_reaches_secret(resolver, schema, anchors),
    }
}

/// Whether an unfollowed keyword in `schema` can reach a secret mark.
fn unfollowed_reaches_secret(
    resolver: &Resolver<'_>,
    schema: &Value,
    anchors: &DynamicAnchors,
) -> bool {
    unfollowed_mentions_secret(resolver, schema, anchors, &mut HashSet::new())
}

/// [`unfollowed_reaches_secret`] within a search that has already expanded the nodes in `seen`.
fn unfollowed_mentions_secret<'a>(
    resolver: &Resolver<'a>,
    schema: &'a Value,
    anchors: &DynamicAnchors,
    seen: &mut HashSet<NodeKey>,
) -> bool {
    schema
        .as_object()
        .into_iter()
        .flatten()
        .any(|(keyword, value)| {
            keywords::classify(keyword, value) == Keyword::Unfollowed
                && mentions_secret(resolver, value, anchors, seen)
        })
}

/// Whether anything `schema` applies, to the node it describes or beneath it, is marked secret.
/// A reference that cannot be resolved counts as secret.
///
/// Each referencing node is expanded at most once per call. A node seen again is either still
/// being expanded, a recursive schema rather than a secret leaf, or was expanded without finding a
/// secret, since finding one ends the search.
fn reaches_secret<'a>(
    resolver: &Resolver<'a>,
    schema: &'a Value,
    anchors: &DynamicAnchors,
    seen: &mut HashSet<NodeKey>,
) -> bool {
    if keywords::has_reference(schema)
        && !seen.insert((std::ptr::from_ref(schema) as usize, resolver.base_uri()))
    {
        return false;
    }
    let Ok(hops) = keywords::hops(resolver, schema) else {
        return true;
    };
    hops.iter().any(|(resolver, hop)| {
        keywords::is_marked(hop)
            || keywords::subschemas_of(hop, &[Keyword::Members, Keyword::InPlace])
                .any(|member| reaches_secret(resolver, member, anchors, seen))
            || match dynamic_targets(resolver, hop, anchors) {
                Ok(targets) => targets
                    .iter()
                    .any(|(resolver, target)| reaches_secret(resolver, target, anchors, seen)),
                Err(_) => true,
            }
            || unfollowed_mentions_secret(resolver, hop, anchors, seen)
    })
}

/// [`reaches_secret`] for a value whose structure is unknown: every object in it may be a schema,
/// so every value is searched, `$defs` and assertion values included. Each object is entered as a
/// scope before anything beneath it is searched, and a scope that cannot be entered counts as
/// secret.
fn mentions_secret<'a>(
    resolver: &Resolver<'a>,
    value: &'a Value,
    anchors: &DynamicAnchors,
    seen: &mut HashSet<NodeKey>,
) -> bool {
    match value {
        Value::Object(entries) => {
            let Ok(resolver) = resolver.at(value) else {
                return true;
            };
            keywords::is_marked(value)
                || (keywords::has_reference(value)
                    && reaches_secret(&resolver, value, anchors, seen))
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

#[cfg(test)]
mod tests {
    use apollo_redaction::SECRET_SCHEMA_KEY;
    use jsonschema::Draft;
    use serde_json::json;

    use super::*;
    use crate::schema_ref::SchemaIndex;

    /// Builds the index, which checks every node against this search, and returns the facts it
    /// recorded for the node at `pointer`, read through every scope on the way.
    fn facts_at(schema: &Value, pointer: &str) -> NodeFacts {
        let index = SchemaIndex::new(schema, Draft::Draft202012).expect("valid test schema");
        let mut resolver = index.resolver();
        let mut node = schema_ref::root(&resolver);
        for segment in pointer.split('/').skip(1) {
            node = &node[segment];
            resolver = resolver.at(node).expect("enterable scope");
        }
        index
            .secret_subtrees()
            .get(&resolver, node)
            .expect("indexing classified the node")
    }

    #[test]
    fn every_meta_schema_matches() {
        for meta in [
            &*referencing::meta::DRAFT4,
            &*referencing::meta::DRAFT6,
            &*referencing::meta::DRAFT7,
            &*referencing::meta::DRAFT201909,
            &*referencing::meta::DRAFT202012,
        ] {
            SchemaIndex::new(meta, Draft::default().detect(meta)).expect("meta-schemas index");
        }
    }

    // A search that caches each node's answer stores `B` as public here: expanding `A` reaches
    // `B`, whose only way to the secret is back through `A`, which is still being expanded.
    #[test]
    fn a_secret_reached_only_around_a_ref_cycle_is_found_from_every_node_on_it() {
        let schema = json!({
            "$defs": {
                "A": {"properties": {
                    "next": {"$ref": "#/$defs/B"},
                    "token": {SECRET_SCHEMA_KEY: true}
                }},
                "B": {"properties": {"back": {"$ref": "#/$defs/A"}}}
            },
            "$ref": "#/$defs/A"
        });
        for pointer in ["/$defs/A", "/$defs/B"] {
            assert!(
                facts_at(&schema, pointer).container_holds_secret,
                "{pointer}"
            );
        }
    }

    // Entered through `extended`, `tree`'s children re-anchor to `extended`, which holds the
    // secret and refers back to `tree`.
    #[test]
    fn a_secret_reached_only_through_dynamic_ref_recursion_is_found() {
        let schema = json!({
            "properties": {"value": {"$ref": "extended"}},
            "$defs": {
                "tree": {
                    "$id": "tree",
                    "$dynamicAnchor": "node",
                    "properties": {"children": {"items": {"$dynamicRef": "#node"}}}
                },
                "extended": {
                    "$id": "extended",
                    "$dynamicAnchor": "node",
                    "$ref": "tree",
                    "properties": {"token": {SECRET_SCHEMA_KEY: true}}
                }
            }
        });
        assert!(facts_at(&schema, "/$defs/tree/properties/children").container_holds_secret);
    }

    // Properties enter one chain of bare `$ref`s at different points, so the pass follows each
    // reference once and links later entries to the part already asked about. Each chain ends in
    // a secret, an unresolvable reference, a cycle or a public schema.
    #[test]
    fn entries_part_way_along_a_ref_chain_match_whatever_ends_it() {
        for end in [
            json!({SECRET_SCHEMA_KEY: true}),
            json!({"$ref": "#/$defs/missing"}),
            json!({"$ref": "#/$defs/c2"}),
            json!({"type": "string"}),
        ] {
            let mut defs = serde_json::Map::new();
            let mut properties = serde_json::Map::new();
            for i in 0..5 {
                defs.insert(
                    format!("c{i}"),
                    json!({"$ref": format!("#/$defs/c{}", i + 1)}),
                );
                properties.insert(format!("p{i}"), json!({"$ref": format!("#/$defs/c{i}")}));
            }
            defs.insert("c5".to_owned(), end);
            let schema = json!({"$defs": defs, "properties": properties});
            SchemaIndex::new(&schema, Draft::Draft202012).expect("valid test schema");
        }
    }

    #[test]
    fn a_secret_reached_through_a_cycle_under_an_unfollowed_keyword_is_found() {
        let schema = json!({
            "$defs": {
                "A": {
                    "not": {"properties": {"x": {"$ref": "#/$defs/B"}}},
                    "properties": {"token": {SECRET_SCHEMA_KEY: true}}
                },
                "B": {"properties": {"y": {"$ref": "#/$defs/A"}}}
            },
            "properties": {
                "a": {"$ref": "#/$defs/A"},
                "b": {"$ref": "#/$defs/B"}
            }
        });
        assert!(facts_at(&schema, "/$defs/A").unfollowed_reaches_secret);
        assert!(facts_at(&schema, "/$defs/B").container_holds_secret);
        assert!(!facts_at(&schema, "/$defs/B").unfollowed_reaches_secret);
    }
}
