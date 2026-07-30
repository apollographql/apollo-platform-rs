//! `apollo-json` baseline — the crate under evaluation.
//!
//! Mutation goes through the builder/sealed cycle. The merge runs as one
//! builder session over all chunks: the first chunk's arena is still shared
//! with the bench setup, so assembly starts on the copy-on-write path, and
//! everything after mutates builder-owned state in place.

use apollo_json::{Document, DocumentBuilder, JsonKind, NewValue, PathSegment, ValueRef};

use super::{Baseline, MUTATED, PathSeg, SPARSE_MUTATION_COUNT, TRACE_KEY};

pub struct ApolloJson;

impl Baseline for ApolloJson {
    const NAME: &'static str = "apollo_json";

    type Doc = Document;

    fn parse(input: Vec<u8>) -> Document {
        Document::parse(input).expect("fixture must parse")
    }

    fn serialize(doc: &Document) -> Vec<u8> {
        doc.to_vec()
    }

    fn sparse_mutate(doc: &mut Document) {
        let paths = collect_string_leaf_paths(doc.root(), SPARSE_MUTATION_COUNT);
        let is_object = matches!(doc.root().kind(), JsonKind::Object);
        let taken = std::mem::replace(doc, Document::null());
        let mut builder = DocumentBuilder::from_document(taken);
        if is_object {
            builder
                .set_path(
                    &[PathSegment::Key(TRACE_KEY)],
                    NewValue::String(MUTATED.into()),
                )
                .expect("root is an object");
        }
        for path in &paths {
            builder
                .set_path(&to_segments(path), NewValue::String(MUTATED.into()))
                .expect("collected path exists");
        }
        *doc = builder.seal();
    }

    fn merge(chunks: Vec<Document>) -> Document {
        // One builder session for the whole fold — the execution-merge shape
        // the builder API is designed for: mutable overlays stay open across
        // chunks and flatten to packed slabs once, at seal.
        let mut chunks = chunks.into_iter();
        let first = chunks.next().expect("at least one chunk");
        let mut builder = DocumentBuilder::from_document(first);
        for chunk in chunks {
            builder.merge(&chunk);
        }
        builder.seal()
    }

    fn to_legacy(doc: &Document) -> serde_json_bytes::Value {
        doc.to_legacy()
    }

    fn from_legacy(legacy: &serde_json_bytes::Value) -> Document {
        Document::from_legacy(legacy)
    }

    fn read_field(doc: &Document, path: &[PathSeg]) -> String {
        let value = path.iter().fold(doc.root(), |value, seg| {
            match seg {
                PathSeg::Key(key) => value.get(key),
                PathSeg::Index(index) => value.index(*index),
            }
            .expect("path resolves")
        });
        match value.kind() {
            JsonKind::String => value.as_str().expect("checked string").into_owned(),
            JsonKind::Number => value.raw_number().expect("checked number").to_owned(),
            JsonKind::Bool | JsonKind::Null => {
                String::from_utf8(value.to_vec()).expect("scalar serializes")
            }
            _ => panic!("path traverses a container"),
        }
    }

    fn compose(cached: &[Document], fragments: &[(usize, Vec<PathSeg>)]) -> Document {
        let mut builder = DocumentBuilder::new();
        for (k, (doc, path)) in fragments.iter().enumerate() {
            let handle = path
                .iter()
                .try_fold(cached[*doc].root_handle(), |handle, seg| match seg {
                    PathSeg::Key(key) => handle.get(key),
                    PathSeg::Index(index) => handle.index(*index),
                })
                .expect("path resolves");
            let key = format!("f{k}");
            builder
                .set_path(
                    &[PathSegment::Key("data"), PathSegment::Key(&key)],
                    NewValue::Node(handle),
                )
                .expect("output path resolves");
        }
        builder.seal()
    }

    fn write_field(doc: &mut Document, path: &[PathSeg], new: &str) {
        let taken = std::mem::replace(doc, Document::null());
        let mut builder = DocumentBuilder::from_document(taken);
        builder
            .set_path(&to_segments(path), NewValue::String(new.into()))
            .expect("path resolves");
        *doc = builder.seal();
    }
}

pub(super) fn to_segments(path: &[PathSeg]) -> Vec<PathSegment<'_>> {
    path.iter()
        .map(|seg| match seg {
            PathSeg::Key(key) => PathSegment::Key(key),
            PathSeg::Index(index) => PathSegment::Index(*index),
        })
        .collect()
}

/// Paths of the first `limit` string leaves in document order, skipping
/// leaves already holding [`MUTATED`]. Iterative DFS; path segments are only
/// materialized while descending.
fn collect_string_leaf_paths(root: ValueRef<'_>, limit: usize) -> Vec<Vec<PathSeg>> {
    let mut found = Vec::new();
    if !matches!(root.kind(), JsonKind::Object | JsonKind::Array) {
        return found;
    }
    let mut stack: Vec<(ValueRef<'_>, usize)> = vec![(root, 0)];
    let mut path: Vec<PathSeg> = Vec::new();
    while let Some((container, next)) = stack.last_mut() {
        if found.len() == limit {
            break;
        }
        let index = *next;
        *next += 1;
        let step = match container.kind() {
            JsonKind::Object => container
                .member_at(index)
                .map(|(key, value)| (PathSeg::Key(key.into_owned()), value)),
            JsonKind::Array => container
                .index(index)
                .map(|value| (PathSeg::Index(index), value)),
            _ => unreachable!("only containers are stacked"),
        };
        let Some((seg, value)) = step else {
            stack.pop();
            path.pop();
            continue;
        };
        match value.kind() {
            JsonKind::String => {
                if value.as_str().as_deref() != Some(MUTATED) {
                    let mut leaf = path.clone();
                    leaf.push(seg);
                    found.push(leaf);
                }
            }
            JsonKind::Object | JsonKind::Array => {
                path.push(seg);
                stack.push((value, 0));
            }
            _ => {}
        }
    }
    found
}
