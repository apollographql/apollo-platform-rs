//! The cache-composition scenario: a long-lived cache of parsed documents,
//! and per request an output document composed from fragments of several
//! cached documents, lightly modified, and serialized. Shared by the
//! `b6_cache_compose` bench, the memory report, and the baseline tests.

use crate::baselines::PathSeg;
use crate::fixtures::{MergeVariant, Size, merge_chunks};

/// Documents in the cache.
pub const DOC_COUNT: usize = 8;
/// Field writes applied to the output per request.
pub const WRITE_COUNT: usize = 5;

/// Fragment granularity pulled per request.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fragments {
    /// Sixteen single-entity subtrees (a few hundred bytes each).
    Entities,
    /// Four whole entity lists (an eighth of the cache each).
    Lists,
}

impl Fragments {
    pub const ALL: [Fragments; 2] = [Fragments::Entities, Fragments::Lists];

    pub fn label(self) -> &'static str {
        match self {
            Fragments::Entities => "entity_fragments",
            Fragments::Lists => "list_fragments",
        }
    }

    fn count(self) -> usize {
        match self {
            Fragments::Entities => 16,
            Fragments::Lists => 4,
        }
    }
}

/// The cached documents' JSON: [`DOC_COUNT`] distinct entity-list documents
/// whose combined size is `total` (so each cached document is roughly
/// `total / 8`).
pub fn cached_documents(total: Size) -> Vec<String> {
    let chunks = merge_chunks(MergeVariant::OverlappingEntities, total);
    assert_eq!(chunks.len(), DOC_COUNT);
    chunks
}

/// Fragment addresses: (cached-document index, path to the fragment),
/// spread deterministically across the cache.
pub fn fragments(cached: &[String], granularity: Fragments) -> Vec<(usize, Vec<PathSeg>)> {
    let entity_counts: Vec<usize> = cached
        .iter()
        .map(|json| {
            let value: serde_json::Value = serde_json::from_str(json).expect("cached doc parses");
            value["data"]["_entities"]
                .as_array()
                .expect("entity document shape")
                .len()
        })
        .collect();
    (0..granularity.count())
        .map(|k| {
            let doc = (k * 3) % cached.len();
            let mut path = vec![
                PathSeg::Key("data".into()),
                PathSeg::Key("_entities".into()),
            ];
            if granularity == Fragments::Entities {
                path.push(PathSeg::Index((k * 37) % entity_counts[doc]));
            }
            (doc, path)
        })
        .collect()
}

/// Paths written in the composed output (every fragment contains entity
/// objects with an `id`).
pub fn write_paths(granularity: Fragments) -> Vec<Vec<PathSeg>> {
    (0..WRITE_COUNT)
        .map(|k| {
            let fragment = k % granularity.count();
            let mut path = vec![
                PathSeg::Key("data".into()),
                PathSeg::Key(format!("f{fragment}")),
            ];
            if granularity == Fragments::Lists {
                path.push(PathSeg::Index(k * 11));
            }
            path.push(PathSeg::Key("id".into()));
            path
        })
        .collect()
}
