use std::collections::HashMap;
use std::collections::HashSet;
use std::sync::Arc;

use referencing::{Draft, Registry, Uri};
use serde_json::Value;

use crate::secrets::SecretSubtrees;

pub(crate) const BASE_URI: &str = "json-schema:///";

#[derive(Debug)]
pub(crate) enum BuildError {
    Registry(referencing::Error),
    DuplicateResourceId(String),
    DuplicateAnchor { uri: String, name: String },
    UnresolvedReference(String),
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
            Self::UnresolvedReference(reference) => write!(
                f,
                "the reference '{reference}' does not resolve in the supplied schema under the \
                 selected draft"
            ),
        }
    }
}

#[cfg(test)]
pub(crate) fn build_registry(
    schema: &Value,
    draft: Draft,
) -> Result<Registry<'static>, BuildError> {
    build(schema, draft).map(|(registry, _)| registry)
}

fn build(schema: &Value, draft: Draft) -> Result<(Registry<'static>, DynamicAnchors), BuildError> {
    let registry = prepare_registry(schema, draft)?;
    let anchors = reject_ambiguous_references(&registry, draft)?;
    Ok((registry, anchors))
}

/// A schema registered for resolving its references, with the draft it is read under and the
/// redaction facts that depend on the schema alone.
pub(crate) struct SchemaIndex {
    registry: Registry<'static>,
    draft: Draft,
    anchors: DynamicAnchors,
    secret_subtrees: SecretSubtrees,
}

impl SchemaIndex {
    pub(crate) fn new(schema: &Value, draft: Draft) -> Result<Self, BuildError> {
        let (registry, anchors) = build(schema, draft)?;
        // The registry keeps its documents behind `Arc`s, so the node addresses this records stay
        // valid when the registry moves into the index.
        let secret_subtrees = SecretSubtrees::new(&root_resolver(&registry, draft), &anchors);
        #[cfg(any(test, feature = "__check-secret-facts"))]
        crate::secrets::oracle::assert_matches(
            &secret_subtrees,
            &root_resolver(&registry, draft),
            &anchors,
        );
        Ok(Self {
            registry,
            draft,
            anchors,
            secret_subtrees,
        })
    }

    pub(crate) fn secret_subtrees(&self) -> &SecretSubtrees {
        &self.secret_subtrees
    }

    pub(crate) fn anchors(&self) -> &DynamicAnchors {
        &self.anchors
    }

    pub(crate) fn registry(&self) -> &Registry<'static> {
        &self.registry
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
/// write an anchor as a fragment-only `$id` (draft 4: `id`), such as `"$id": "#Name"`.
fn anchor_names(draft: Draft, node: &Value) -> impl Iterator<Item = &str> {
    let (keywords, fragment_only): (&[&str], bool) = match draft {
        Draft::Draft4 => (&["id"], true),
        Draft::Draft6 | Draft::Draft7 => (&["$id"], true),
        Draft::Draft201909 => (&["$anchor"], false),
        _ => (&["$anchor", "$dynamicAnchor"], false),
    };
    keywords
        .iter()
        .filter_map(|keyword| node.get(*keyword).and_then(Value::as_str))
        .filter_map(move |name| {
            if fragment_only {
                name.strip_prefix('#').filter(|name| !name.is_empty())
            } else {
                Some(name)
            }
        })
}

#[derive(Default)]
struct Claimed<'a> {
    // The declaring node too, so a second id or anchor found at an already-claimed location
    // through a reference can be told from a real collision: a bundled meta-schema reached
    // through `$ref`/`$dynamicRef` can be registered twice, once under its own id and once as
    // this scan's starting document, and the two registrations are the same content rather than
    // two schemas disagreeing about what that location means.
    ids: HashMap<String, &'a Value>,
    anchors: HashMap<(String, String), &'a Value>,
    dynamic: DynamicAnchors,
}

/// Every schema a `$dynamicRef` or `$recursiveRef` could resolve to, whatever path the evaluation
/// took to reach the reference.
#[derive(Default)]
pub(crate) struct DynamicAnchors {
    /// Absolute URIs of each `$dynamicAnchor`, by anchor name.
    named: HashMap<String, Vec<String>>,
    /// Absolute URIs of each resource declaring `$recursiveAnchor: true`.
    recursive: Vec<String>,
}

// Two resources can resolve to the same URI, and two anchors in one resource can share a name.
// Either way the reference selects one of them arbitrarily, and keywords on the loser -- including
// the annotation that marks a field secret -- are ignored. Refuse the schema rather than apply
// only the winner's keywords. A custom keyword's schema can be reachable only through a reference,
// not through any keyword this draft recognizes as a subresource, so references are followed too.
// The same walk records every dynamic anchor.
fn reject_ambiguous_references(
    registry: &Registry<'_>,
    draft: Draft,
) -> Result<DynamicAnchors, BuildError> {
    fn claim<'a>(
        resolver: &Resolver<'a>,
        node: &'a Value,
        claimed: &mut Claimed<'a>,
    ) -> Result<(), BuildError> {
        let base_uri = || resolver.inner.base_uri().as_str().to_owned();
        if resolver.draft.create_resource_ref(node).id().is_some() {
            match claimed.ids.entry(base_uri()) {
                std::collections::hash_map::Entry::Vacant(entry) => {
                    entry.insert(node);
                }
                std::collections::hash_map::Entry::Occupied(entry) if *entry.get() != node => {
                    return Err(BuildError::DuplicateResourceId(base_uri()));
                }
                std::collections::hash_map::Entry::Occupied(_) => {}
            }
        }
        // One node may spell the same name as both `$anchor` and `$dynamicAnchor`; that resolves
        // to a single location and loses nothing.
        let mut names: Vec<&str> = anchor_names(resolver.draft, node).collect();
        names.dedup();
        for name in names {
            match claimed.anchors.entry((base_uri(), name.to_owned())) {
                std::collections::hash_map::Entry::Vacant(entry) => {
                    entry.insert(node);
                }
                std::collections::hash_map::Entry::Occupied(entry) if *entry.get() != node => {
                    return Err(BuildError::DuplicateAnchor {
                        uri: base_uri(),
                        name: name.to_owned(),
                    });
                }
                std::collections::hash_map::Entry::Occupied(_) => {}
            }
        }
        if !matches!(
            resolver.draft,
            Draft::Draft4 | Draft::Draft6 | Draft::Draft7 | Draft::Draft201909
        ) && let Some(name) = node.get("$dynamicAnchor").and_then(Value::as_str)
        {
            let uri = format!("{}#{name}", base_uri());
            claimed
                .dynamic
                .named
                .entry(name.to_owned())
                .or_default()
                .push(uri);
        }
        if node.get("$recursiveAnchor") == Some(&Value::Bool(true)) {
            claimed.dynamic.recursive.push(base_uri());
        }
        Ok(())
    }

    fn declare<'a>(
        resolver: &Resolver<'a>,
        node: &'a Value,
        declared: &mut HashSet<usize>,
        claimed: &mut Claimed<'a>,
        references: &mut Vec<(Resolver<'a>, &'a Value)>,
    ) -> Result<(), BuildError> {
        // A subresource that cannot be entered is reported by the path that reads it.
        let Ok(resolver) = resolver.at(node) else {
            return Ok(());
        };
        // A node reached by more than one structural path is claimed only the first time.
        if !declared.insert(std::ptr::from_ref(node) as usize) {
            return Ok(());
        }
        claim(&resolver, node, claimed)?;
        references.push((resolver.clone(), node));
        for subresource in resolver.draft.subresources_of(node) {
            declare(&resolver, subresource, declared, claimed, references)?;
        }
        Ok(())
    }

    let resolver = root_resolver(registry, draft);
    let mut declared = HashSet::new();
    let mut claimed = Claimed::default();
    let mut references = Vec::new();
    // Index declarations through their structural resource scopes before dynamic evaluation can
    // revisit a node with a different base URI. The latter scope is for resolving references, not
    // for deciding which resource owns the selected node's anchor declaration.
    declare(
        &resolver,
        root(&resolver),
        &mut declared,
        &mut claimed,
        &mut references,
    )?;

    let mut evaluated = HashSet::new();
    while let Some((resolver, node)) = references.pop() {
        if !evaluated.insert(
            resolver
                .state_key(node)
                .expect("resolver already entered node"),
        ) {
            continue;
        }
        // A reference can name a schema no keyword this draft recognizes as a subresource
        // structurally contains, such as one nested under a custom keyword. Discovering it only
        // when something resolves a reference to it would let its anchor collide unnoticed.
        let Ok(results) = reference_target_results(&resolver, node) else {
            continue;
        };
        let mut targets = Vec::with_capacity(results.len());
        let mut unresolved = None;
        for result in results {
            match result {
                Ok(target) => targets.push(target),
                Err(reference) => unresolved = unresolved.or(Some(reference)),
            }
        }
        // Preserve the established fail-open behavior for a lone unresolved reference. A mixed
        // result is different: dropping the successful edge would make the ambiguity scan
        // incomplete, so reject it before instance diagnostics can expose a secret.
        if let Some(reference) = unresolved
            && !targets.is_empty()
        {
            return Err(BuildError::UnresolvedReference(reference));
        }
        for (target_resolver, target) in targets {
            declare(
                &target_resolver,
                target,
                &mut declared,
                &mut claimed,
                &mut references,
            )?;
            // Even an already declared node must be evaluated in this dynamic scope: the same
            // reference keyword can resolve to a different target depending on which dynamic
            // anchors are in scope when it is reached.
            references.push((target_resolver, target));
        }
    }
    Ok(claimed.dynamic)
}

// Keep the resolved node's scope: a fragment refers to its resource, which may have its own $id.
#[derive(Clone)]
pub(crate) struct Resolver<'a> {
    inner: referencing::Resolver<'a>,
    registry: &'a Registry<'a>,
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
    pub(crate) fn base_uri(&self) -> Arc<Uri<String>> {
        self.inner.base_uri()
    }

    /// This resolver entered into `node`'s own scope: its `$id` (draft 4 `id`) resolved against
    /// the current base, and its `$schema`. `node` must sit directly in the current scope: a
    /// resource between them that was not entered first would be skipped.
    pub(crate) fn at(&self, node: &'a Value) -> Result<Self, ResolveError> {
        // A lookup already entered its target's scope; applying a relative $id twice changes it.
        if std::ptr::eq(self.node, node) {
            return Ok(self.clone());
        }
        let draft = self.draft.detect(node);
        let inner = self
            .inner
            .in_subresource(draft.create_resource_ref(node))
            .map_err(|_| ResolveError::Unresolved)?;
        Ok(Self {
            inner,
            draft,
            node,
            ..*self
        })
    }

    /// The schema `reference` names, looked up from a dynamic scope holding only its own
    /// resource. A dynamic anchor looked up from this resolver's scope instead re-anchors to the
    /// outermost anchor of the same name the scope passed through, so the result would depend on
    /// the path that led here.
    fn lookup_unscoped(&self, reference: &str) -> Result<(Self, &'a Value), ResolveError> {
        let (resource, fragment) = reference.split_once('#').unwrap_or((reference, ""));
        let base = self.inner.base_uri();
        let resource = if resource.is_empty() {
            base
        } else {
            self.registry
                .resolve_uri(&base.borrow(), resource)
                .map_err(|_| ResolveError::Unresolved)?
        };
        let (node, inner, draft) = self
            .registry
            .resolver((*resource).clone())
            .lookup(&format!("#{fragment}"))
            .map_err(|_| ResolveError::Unresolved)?
            .into_inner();
        Ok((
            Self {
                inner,
                draft,
                node,
                ..*self
            },
            node,
        ))
    }

    /// Distinguishes a reference-bearing node that must be re-evaluated because it was reached
    /// through a different dynamic scope -- where the same `$dynamicRef` can resolve to a
    /// different target -- from one already evaluated in an equivalent scope.
    fn state_key(&self, schema: &'a Value) -> Result<ReferenceState, ResolveError> {
        let resolver = self.at(schema)?;
        let mut seen_scopes = HashSet::new();
        Ok(ReferenceState {
            node: std::ptr::from_ref(schema) as usize,
            base_uri: resolver.inner.base_uri().as_str().to_owned(),
            dynamic_scope: resolver
                .inner
                .dynamic_scope()
                .iter()
                .map(|uri| uri.as_str().to_owned())
                .filter(|uri| seen_scopes.insert(uri.clone()))
                .collect(),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct ReferenceState {
    node: usize,
    base_uri: String,
    dynamic_scope: Vec<String>,
}

pub(crate) fn root_resolver<'a>(registry: &'a Registry<'a>, draft: Draft) -> Resolver<'a> {
    let base_uri = referencing::uri::from_str(BASE_URI).expect("valid base URI");
    let inner = registry.resolver(base_uri);
    let node = inner.lookup("").expect("registered root").contents();
    let inner = inner
        .in_subresource(draft.create_resource_ref(node))
        .expect("registered root ID");
    Resolver {
        inner,
        registry,
        draft,
        node,
    }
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
    *resolver = Resolver {
        inner,
        draft,
        node,
        ..*resolver
    };
    Ok(Some(node))
}

type ReferenceTarget<'a> = (Resolver<'a>, &'a Value);
/// A target, or the reference as written when it does not resolve.
type ReferenceTargetResult<'a> = Result<ReferenceTarget<'a>, String>;

/// Resolves `$ref` and, from 2020-12, `$dynamicRef`, returning one result per reference. A
/// failed lookup is reported as the reference as written, so the caller can tell a node whose
/// references all failed from one where a sibling still resolved.
///
/// 2019-09's `$recursiveRef` is deliberately not resolved here: it re-anchors to the outermost
/// `$recursiveAnchor` in the *actual* dynamic scope, which this function has no evaluation path
/// to reconstruct, and doing so against a bundled meta-schema can resolve into a second, distinct
/// copy of a resource this scan has already declared under the same URI. A declaration reachable
/// only behind a `$recursiveRef` keeps the established fail-open behavior for an unresolved
/// reference; actual secret discovery still follows it, through [`dynamic_targets`].
fn reference_target_results<'a>(
    resolver: &Resolver<'a>,
    schema: &'a Value,
) -> Result<Vec<ReferenceTargetResult<'a>>, ResolveError> {
    let resolver = resolver.at(schema)?;
    let lookup = |reference: &'a Value| -> ReferenceTargetResult<'a> {
        let text = reference.as_str().ok_or_else(|| reference.to_string())?;
        let resolve = |text| resolver.inner.lookup(text).map_err(|_| text.to_owned());
        let (node, inner, draft) = resolve(text)?.into_inner();
        // A JSON Pointer through a keyword the draft doesn't treat as holding schemas, such as a
        // custom one, reaches its target without entering the target's own `$id`. Entering it
        // from the parent instead gives the target its own scope whichever keywords led there.
        let inner = if text.contains("#/")
            && let Some((parent, _)) = text.rsplit_once('/')
        {
            let (_, parent, _) = resolve(parent)?.into_inner();
            parent
                .in_subresource(draft.create_resource_ref(node))
                .map_err(|_| text.to_owned())?
        } else {
            inner
        };
        let target = Resolver {
            inner,
            registry: resolver.registry,
            draft,
            node,
        };
        Ok((target, node))
    };

    let mut targets = Vec::with_capacity(2);
    if let Some(reference) = schema.get("$ref") {
        targets.push(lookup(reference));
    }
    if matches!(resolver.draft, Draft::Draft202012 | Draft::Unknown)
        && let Some(reference) = schema.get("$dynamicRef")
    {
        targets.push(lookup(reference));
    }
    Ok(targets)
}

#[cfg(test)]
pub(crate) fn resolve_ref<'a>(
    resolver: &Resolver<'a>,
    schema: &'a Value,
) -> Result<(Resolver<'a>, &'a Value), ResolveError> {
    resolve_ref_with(resolver, schema, |_, _| ())
}

/// Follows `schema`'s `$ref` chain to the node it ends at, calling `inspect` on every node of the
/// chain, `schema` and the node the chain ends at included, with a resolver scoped to that node.
/// Sharing this walk keeps a caller that reads a keyword at each hop looking at exactly the nodes
/// the resolved type comes from.
///
/// # Errors
///
/// Fails when a reference cannot be resolved, or when the chain revisits a node and so describes
/// no type at all.
pub(crate) fn resolve_ref_with<'a>(
    resolver: &Resolver<'a>,
    mut schema: &'a Value,
    mut inspect: impl FnMut(&Resolver<'a>, &'a Value),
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
        inspect(&resolver, schema);
        let Some(target) = follow_ref_once(&mut resolver, schema)? else {
            return Ok((resolver, schema));
        };
        seen.push(node);
        schema = target;
    }
}

/// Every schema a reference in `schema` could re-anchor to under some dynamic scope: the target
/// of its `$dynamicRef` or `$recursiveRef`, and each dynamic anchor that reference, or a `$ref`
/// naming an anchor, could resolve to. Every target is looked up on its own, so the result depends
/// only on `schema` and its resource, never on the path that reached it.
///
/// # Errors
///
/// Fails when the reference is not a string or one of its targets cannot be resolved.
pub(crate) fn dynamic_targets<'a>(
    resolver: &Resolver<'a>,
    schema: &'a Value,
    anchors: &DynamicAnchors,
) -> Result<Vec<(Resolver<'a>, &'a Value)>, ResolveError> {
    // Only a plain-name fragment names an anchor; a JSON pointer fragment reads like `$ref`.
    let anchor_name = |reference: &'a str| {
        reference
            .split_once('#')
            .map(|(_, name)| name)
            .filter(|name| !name.is_empty() && !name.starts_with('/'))
    };
    let named = |name| {
        anchors
            .named
            .get(name)
            .into_iter()
            .flatten()
            .map(String::as_str)
    };
    let mut uris = Vec::new();
    // `$dynamicRef`/`$dynamicAnchor` apply only from 2020-12, and `$recursiveRef` only in
    // 2019-09; a sibling of that name in another draft is unrecognized data, not a reference.
    if matches!(resolver.draft, Draft::Draft202012 | Draft::Unknown) {
        if let Some(reference) = schema.get("$dynamicRef") {
            let reference = reference.as_str().ok_or(ResolveError::Unresolved)?;
            uris.push(reference);
            uris.extend(anchor_name(reference).into_iter().flat_map(named));
        }
        // The validator's lookup re-anchors a `$ref` to a dynamic anchor through the dynamic
        // scope too, so every anchor of that name is a target.
        if let Some(name) = schema
            .get("$ref")
            .and_then(Value::as_str)
            .and_then(anchor_name)
        {
            uris.extend(named(name));
        }
    }
    if resolver.draft == Draft::Draft201909
        && let Some(reference) = schema.get("$recursiveRef")
    {
        uris.push(reference.as_str().ok_or(ResolveError::Unresolved)?);
        uris.extend(anchors.recursive.iter().map(String::as_str));
    }
    let resolver = resolver.at(schema)?;
    uris.into_iter()
        .map(|uri| resolver.lookup_unscoped(uri))
        .collect()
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
