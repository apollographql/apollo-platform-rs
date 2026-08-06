//! Minimal copy-on-write document model exposing the two candidate mutation
//! APIs for the execution merge:
//!
//! - **`make_mut` style**: mutate through a shared [`Doc`] handle; nodes are
//!   mutated in place when uniquely owned and path-copied when shared.
//! - **builder/sealed**: assemble in a fully-owned [`DocBuilder`] (always
//!   in-place), then [`DocBuilder::seal`] into an immutable [`Doc`].
//!
//! Objects are flat key-value vectors per the design's data-structure
//! decision. Sharing is per-node `Arc` here purely so `Arc::make_mut` gives
//! the unique-vs-shared behavior the real arena implements differently; the
//! *relative* costs of the two APIs are what the spike measures.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// Nodes cloned by copy-on-write since process start (instrumentation).
static PATH_COPIES: AtomicU64 = AtomicU64::new(0);

/// Resets the copy-on-write clone counter.
pub fn reset_path_copies() {
    PATH_COPIES.store(0, Ordering::Relaxed);
}

/// Copy-on-write clones performed since the last reset.
pub fn path_copies() -> u64 {
    PATH_COPIES.load(Ordering::Relaxed)
}

#[derive(Clone, Debug)]
pub enum Node {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Arc<Node>>),
    Obj(Vec<(String, Arc<Node>)>),
}

impl Node {
    pub fn from_json(json: &str) -> Arc<Node> {
        fn conv(v: &serde_json::Value) -> Arc<Node> {
            Arc::new(match v {
                serde_json::Value::Null => Node::Null,
                serde_json::Value::Bool(b) => Node::Bool(*b),
                serde_json::Value::Number(n) => Node::Num(n.as_f64().unwrap_or(0.0)),
                serde_json::Value::String(s) => Node::Str(s.clone()),
                serde_json::Value::Array(items) => Node::Arr(items.iter().map(conv).collect()),
                serde_json::Value::Object(entries) => {
                    Node::Obj(entries.iter().map(|(k, v)| (k.clone(), conv(v))).collect())
                }
            })
        }
        conv(&serde_json::from_str(json).expect("chunk parses"))
    }
}

/// `Arc::make_mut` with instrumentation: counts the clone that happens when
/// the node is shared.
fn make_mut(node: &mut Arc<Node>) -> &mut Node {
    if Arc::strong_count(node) > 1 {
        PATH_COPIES.fetch_add(1, Ordering::Relaxed);
    }
    Arc::make_mut(node)
}

/// Deep-merges `patch` into `target` (objects merge per key, everything else
/// replaces), path-copying only where `target` is shared.
fn merge_into(target: &mut Arc<Node>, patch: &Arc<Node>) {
    let (Node::Obj(_), Node::Obj(patch_entries)) = (target.as_ref(), patch.as_ref()) else {
        // Non-object patches replace the node: a reference, not a copy.
        *target = Arc::clone(patch);
        return;
    };
    let Node::Obj(target_entries) = make_mut(target) else {
        unreachable!("checked above");
    };
    for (key, value) in patch_entries {
        match target_entries.iter_mut().find(|(k, _)| k == key) {
            Some((_, existing)) if key == "_entities" => merge_entities(existing, value),
            Some((_, existing)) => merge_into(existing, value),
            None => target_entries.push((key.clone(), Arc::clone(value))),
        }
    }
}

/// Merges entity lists index-wise, as the execution merge does when several
/// subgraph responses carry the same `_entities` ordering.
fn merge_entities(target: &mut Arc<Node>, patch: &Arc<Node>) {
    let (Node::Arr(_), Node::Arr(patch_items)) = (target.as_ref(), patch.as_ref()) else {
        *target = Arc::clone(patch);
        return;
    };
    let Node::Arr(target_items) = make_mut(target) else {
        unreachable!("checked above");
    };
    for (i, item) in patch_items.iter().enumerate() {
        match target_items.get_mut(i) {
            Some(existing) => merge_into(existing, item),
            None => target_items.push(Arc::clone(item)),
        }
    }
}

/// An immutable, shareable document.
#[derive(Clone)]
pub struct Doc {
    root: Arc<Node>,
}

impl Doc {
    pub fn empty() -> Self {
        Doc {
            root: Arc::new(Node::Obj(Vec::new())),
        }
    }

    /// `make_mut`-style merge: in place while `self` is uniquely owned,
    /// path-copying once any part of the spine is shared.
    pub fn merge_chunk(&mut self, chunk: &Arc<Node>) {
        merge_into(&mut self.root, chunk);
    }

    pub fn root(&self) -> &Arc<Node> {
        &self.root
    }
}

/// A mutable document under assembly. Uniquely owned by construction, so
/// every mutation is in place; `seal` freezes it into a shareable [`Doc`].
pub struct DocBuilder {
    doc: Doc,
}

impl DocBuilder {
    pub fn new() -> Self {
        DocBuilder { doc: Doc::empty() }
    }

    pub fn merge_chunk(&mut self, chunk: &Arc<Node>) {
        self.doc.merge_chunk(chunk);
    }

    pub fn seal(self) -> Doc {
        self.doc
    }
}

impl Default for DocBuilder {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn get<'a>(node: &'a Arc<Node>, path: &[&str]) -> &'a Arc<Node> {
        path.iter().fold(node, |n, key| {
            let Node::Obj(entries) = n.as_ref() else {
                panic!("expected object at {key}");
            };
            &entries.iter().find(|(k, _)| k == key).expect(key).1
        })
    }

    /// Composing three source documents shares their subtrees by reference:
    /// untouched subtrees in the composition are pointer-identical to the
    /// source nodes, not copies.
    #[test]
    fn composition_references_source_subtrees() {
        let a = Node::from_json(r#"{"data":{"a":{"x":1}}}"#);
        let b = Node::from_json(r#"{"data":{"b":{"y":2}}}"#);
        let c = Node::from_json(r#"{"data":{"c":{"z":3}}}"#);

        let mut builder = DocBuilder::new();
        for chunk in [&a, &b, &c] {
            builder.merge_chunk(chunk);
        }
        let doc = builder.seal();

        for (source, key) in [(&a, "a"), (&b, "b"), (&c, "c")] {
            assert!(
                Arc::ptr_eq(get(doc.root(), &["data", key]), get(source, &["data", key])),
                "composed subtree {key} must reference the source, not copy it"
            );
        }
    }

    /// Mutating a document that is already shared: the merge path-copies its
    /// spine, and the earlier share (and the source documents) never observe
    /// the mutation.
    #[test]
    fn mutating_a_shared_document_isolates_the_share() {
        let a = Node::from_json(r#"{"data":{"a":{"x":1}}}"#);
        let mut doc = Doc::empty();
        doc.merge_chunk(&a);

        let shared = doc.clone();
        let patch = Node::from_json(r#"{"data":{"a":{"x":99}}}"#);
        doc.merge_chunk(&patch);

        let read = |d: &Doc| {
            let Node::Num(n) = get(d.root(), &["data", "a", "x"]).as_ref() else {
                panic!("expected number");
            };
            *n
        };
        assert_eq!(read(&doc), 99.0);
        assert_eq!(read(&shared), 1.0, "the earlier share must be unaffected");
        let Node::Num(source) = get(&a, &["data", "a", "x"]).as_ref() else {
            panic!("expected number");
        };
        assert_eq!(*source, 1.0, "the source document must be unaffected");
    }
}
