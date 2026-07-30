//! Common interface over the JSON stacks the gate compares.
//!
//! The benches are written once against [`Baseline`] and instantiated for
//! plain `serde_json` (the reference owned DOM), `serde_json_bytes` (what
//! the router uses today), raw `sonic-rs` and raw `simd-json` (what a plain
//! fast parser costs without any sharing machinery), and `apollo-json` (the
//! crate under evaluation).

mod apollo;
mod serde;
mod simd;
mod sjb;
mod sonic;

pub use apollo::ApolloJson;
pub use serde::SerdeJson;
pub use simd::SimdJson;
pub use sjb::SerdeJsonBytes;
pub use sonic::SonicRs;

/// One step of an owned, precomputed path to a value.
#[derive(Clone, Debug)]
pub enum PathSeg {
    Key(String),
    Index(usize),
}

/// Paths of the first `limit` scalar leaves of `json` in document order,
/// computed independently of the measured stacks (used by the sparse-access
/// benchmark and the mutation memory report).
pub fn scalar_leaf_paths(json: &str, limit: usize) -> Vec<Vec<PathSeg>> {
    let root: serde_json::Value = serde_json::from_str(json).expect("fixture parses");
    let mut found = Vec::new();
    let mut stack: Vec<(&serde_json::Value, Vec<PathSeg>)> = vec![(&root, Vec::new())];
    while let Some((value, path)) = stack.pop() {
        if found.len() == limit {
            break;
        }
        match value {
            serde_json::Value::Object(map) => {
                for (key, child) in map.iter().rev() {
                    let mut path = path.clone();
                    path.push(PathSeg::Key(key.clone()));
                    stack.push((child, path));
                }
            }
            serde_json::Value::Array(items) => {
                for (index, child) in items.iter().enumerate().rev() {
                    let mut path = path.clone();
                    path.push(PathSeg::Index(index));
                    stack.push((child, path));
                }
            }
            _ => found.push(path),
        }
    }
    found
}

/// Root key inserted by [`Baseline::sparse_mutate`].
pub(crate) const TRACE_KEY: &str = "_apolloTrace";
/// Value written by every sparse mutation.
pub(crate) const MUTATED: &str = "apollo-json-benchmark-mutated-value";
/// Number of string leaves rewritten by [`Baseline::sparse_mutate`].
pub(crate) const SPARSE_MUTATION_COUNT: usize = 5;

/// Adapter over one baseline JSON stack.
pub trait Baseline {
    /// Name used in bench IDs and reports.
    const NAME: &'static str;

    /// The stack's owned document type.
    type Doc: Clone;

    /// Parses a document, consuming the input buffer (simd-json parses in
    /// place; the other stacks borrow it).
    fn parse(input: Vec<u8>) -> Self::Doc;

    /// Serializes the document to JSON bytes.
    fn serialize(doc: &Self::Doc) -> Vec<u8>;

    /// Plugin-style sparse mutation: inserts one key at the root and rewrites
    /// the first [`SPARSE_MUTATION_COUNT`] string leaves in traversal order.
    fn sparse_mutate(doc: &mut Self::Doc);

    /// Execution-style deep merge of response chunks, in order, into one
    /// document: object keys union recursively, array elements merge
    /// index-wise (extras appended), scalars replace.
    fn merge(chunks: Vec<Self::Doc>) -> Self::Doc;

    /// Converts to the router's legacy `serde_json_bytes::Value`. For the
    /// `serde_json_bytes` baseline this is a deep clone — the cost of handing
    /// a plugin an owned copy today.
    fn to_legacy(doc: &Self::Doc) -> serde_json_bytes::Value;

    /// Converts from the legacy `serde_json_bytes::Value`.
    fn from_legacy(legacy: &serde_json_bytes::Value) -> Self::Doc;

    /// Reads the scalar at `path`, rendered as text (plugin-style field
    /// read). The path is precomputed and must resolve to a scalar.
    fn read_field(doc: &Self::Doc, path: &[PathSeg]) -> String;

    /// Overwrites the value at `path` with a string (plugin-style field
    /// modification).
    fn write_field(doc: &mut Self::Doc, path: &[PathSeg], value: &str);

    /// Cache-composition: builds a fresh output document of the shape
    /// `{"data":{"f0":<fragment>,"f1":...}}` from fragments of long-lived
    /// cached documents, addressed as (cached-document index, path). The
    /// cached documents must remain unmodified afterwards — each stack uses
    /// its natural isolation-preserving mechanism (deep-copying the
    /// fragments for the by-value stacks, adoption by reference for
    /// apollo-json).
    fn compose(cached: &[Self::Doc], fragments: &[(usize, Vec<PathSeg>)]) -> Self::Doc;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{self, MergeVariant, Shape, Size};

    fn normalized(bytes: &[u8]) -> serde_json::Value {
        serde_json::from_slice(bytes).expect("baseline output must be valid JSON")
    }

    fn round_trip_preserves_document<B: Baseline>() {
        let json = fixtures::generate(Shape::EntityHeavy, Size::Kb10);
        let doc = B::parse(json.clone().into_bytes());
        assert_eq!(
            normalized(&B::serialize(&doc)),
            normalized(json.as_bytes()),
            "{} round trip",
            B::NAME
        );
    }

    fn sparse_mutation_rewrites_leaves<B: Baseline>() {
        let json = fixtures::generate(Shape::EntityHeavy, Size::Kb10);
        let mut doc = B::parse(json.clone().into_bytes());
        B::sparse_mutate(&mut doc);
        let mutated = normalized(&B::serialize(&doc));
        assert_ne!(mutated, normalized(json.as_bytes()), "{}", B::NAME);
        assert_eq!(
            mutated[TRACE_KEY],
            serde_json::json!(MUTATED),
            "{}",
            B::NAME
        );
        let rewritten = serde_json::to_string(&mutated)
            .unwrap()
            .matches(MUTATED)
            .count();
        // Root insertion plus the rewritten leaves.
        assert_eq!(rewritten, SPARSE_MUTATION_COUNT + 1, "{}", B::NAME);
    }

    fn merge_agrees_with_reference<B: Baseline>(variant: MergeVariant) {
        let chunks = fixtures::merge_chunks(variant, Size::Kb10);
        let docs = chunks
            .iter()
            .map(|c| B::parse(c.clone().into_bytes()))
            .collect::<Vec<_>>();
        let acc = B::merge(docs);
        let mut reference = normalized(chunks[0].as_bytes());
        for chunk in &chunks[1..] {
            reference_merge(&mut reference, normalized(chunk.as_bytes()));
        }
        assert_eq!(
            normalized(&B::serialize(&acc)),
            reference,
            "{} {:?}",
            B::NAME,
            variant
        );
    }

    /// Independent merge implementation on `serde_json::Value`, used as the
    /// expected result for every baseline's merge.
    fn reference_merge(target: &mut serde_json::Value, chunk: serde_json::Value) {
        use serde_json::Value;
        match (target, chunk) {
            (Value::Object(t), Value::Object(c)) => {
                for (k, v) in c {
                    match t.get_mut(&k) {
                        Some(tv) => reference_merge(tv, v),
                        None => {
                            t.insert(k, v);
                        }
                    }
                }
            }
            (Value::Array(t), Value::Array(c)) => {
                for (i, v) in c.into_iter().enumerate() {
                    if i < t.len() {
                        reference_merge(&mut t[i], v);
                    } else {
                        t.push(v);
                    }
                }
            }
            (t, c) => *t = c,
        }
    }

    fn legacy_conversion_round_trips<B: Baseline>() {
        let json = fixtures::generate(Shape::EntityHeavy, Size::Kb10);
        let doc = B::parse(json.clone().into_bytes());
        let legacy = B::to_legacy(&doc);
        assert_eq!(
            normalized(serde_json::to_vec(&legacy).unwrap().as_slice()),
            normalized(json.as_bytes()),
            "{} to_legacy",
            B::NAME
        );
        let back = B::from_legacy(&legacy);
        assert_eq!(
            normalized(&B::serialize(&back)),
            normalized(json.as_bytes()),
            "{} from_legacy",
            B::NAME
        );
    }

    fn field_access_agrees_with_reference<B: Baseline>() {
        let json = fixtures::generate(Shape::EntityHeavy, Size::Kb10);
        let mut doc = B::parse(json.clone().into_bytes());
        let path = [
            PathSeg::Key("data".into()),
            PathSeg::Key("_entities".into()),
            PathSeg::Index(0),
            PathSeg::Key("id".into()),
        ];
        let reference = normalized(json.as_bytes())["data"]["_entities"][0]["id"]
            .as_str()
            .expect("entity ids are strings")
            .to_owned();
        assert_eq!(B::read_field(&doc, &path), reference, "{}", B::NAME);

        let npath = [
            PathSeg::Key("data".into()),
            PathSeg::Key("_entities".into()),
            PathSeg::Index(0),
            PathSeg::Key("quantityAvailable".into()),
        ];
        let number: f64 = B::read_field(&doc, &npath).parse().expect("number renders");
        let reference = normalized(json.as_bytes())["data"]["_entities"][0]["quantityAvailable"]
            .as_f64()
            .expect("quantity is a number");
        assert_eq!(number, reference, "{}", B::NAME);

        B::write_field(&mut doc, &path, MUTATED);
        assert_eq!(B::read_field(&doc, &path), MUTATED, "{}", B::NAME);
    }

    /// Cache-composition scenario: the output matches a reference built with
    /// serde_json, and — the isolation obligation — every cached document
    /// serializes byte-identically to its pre-composition form even after
    /// the output was mutated.
    fn cache_composition_preserves_cached_documents<B: Baseline>(
        granularity: crate::compose::Fragments,
    ) {
        let cached_json = crate::compose::cached_documents(Size::Kb100);
        let fragments = crate::compose::fragments(&cached_json, granularity);
        let writes = crate::compose::write_paths(granularity);

        let cached: Vec<B::Doc> = cached_json
            .iter()
            .map(|json| B::parse(json.clone().into_bytes()))
            .collect();
        let before: Vec<Vec<u8>> = cached.iter().map(|doc| B::serialize(doc)).collect();

        let mut output = B::compose(&cached, &fragments);
        for path in &writes {
            B::write_field(&mut output, path, MUTATED);
        }

        // Reference output built independently.
        let mut data = serde_json::Map::new();
        for (k, (doc, path)) in fragments.iter().enumerate() {
            let fragment = path.iter().fold(
                cached_json[*doc]
                    .parse::<serde_json::Value>()
                    .expect("cached doc parses"),
                |value, seg| match seg {
                    PathSeg::Key(key) => value[key.as_str()].clone(),
                    PathSeg::Index(index) => value[index].clone(),
                },
            );
            data.insert(format!("f{k}"), fragment);
        }
        let mut reference = serde_json::json!({ "data": data });
        for path in &writes {
            let slot = path.iter().fold(&mut reference, |value, seg| match seg {
                PathSeg::Key(key) => &mut value[key.as_str()],
                PathSeg::Index(index) => &mut value[*index],
            });
            *slot = serde_json::json!(MUTATED);
        }
        assert_eq!(
            normalized(&B::serialize(&output)),
            reference,
            "{} {granularity:?}",
            B::NAME
        );

        for (doc, before) in cached.iter().zip(before) {
            assert_eq!(
                B::serialize(doc),
                before,
                "{} {granularity:?}: cached documents must remain untouched",
                B::NAME
            );
        }
    }

    fn check_all<B: Baseline>() {
        round_trip_preserves_document::<B>();
        sparse_mutation_rewrites_leaves::<B>();
        for variant in MergeVariant::ALL {
            merge_agrees_with_reference::<B>(variant);
        }
        legacy_conversion_round_trips::<B>();
        field_access_agrees_with_reference::<B>();
        for granularity in crate::compose::Fragments::ALL {
            cache_composition_preserves_cached_documents::<B>(granularity);
        }
    }

    #[test]
    fn serde_json_baseline() {
        check_all::<SerdeJson>();
    }

    #[test]
    fn serde_json_bytes_baseline() {
        check_all::<SerdeJsonBytes>();
    }

    #[test]
    fn sonic_rs_baseline() {
        check_all::<SonicRs>();
    }

    #[test]
    fn simd_json_baseline() {
        check_all::<SimdJson>();
    }

    #[test]
    fn apollo_json_baseline() {
        check_all::<ApolloJson>();
    }
}
