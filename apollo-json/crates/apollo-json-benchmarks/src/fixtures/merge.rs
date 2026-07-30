//! Multi-chunk inputs for the execution-style merge benchmark (`b2_merge`).
//!
//! Each variant produces [`CHUNK_COUNT`] subgraph-response-shaped documents
//! whose combined size hits the requested [`Size`] target.

use std::fmt::Write;

use rand::RngExt;
use rand_chacha::ChaCha8Rng;

use super::{Size, rng_for};

/// Number of subgraph responses merged per iteration.
pub const CHUNK_COUNT: usize = 8;

/// Merge scenario variants from the benchmark-gate matrix.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum MergeVariant {
    /// Every chunk carries the same entity list; each contributes a distinct
    /// field group per entity, so merging repeatedly mutates overlapping
    /// paths (the mutation-heavy case).
    OverlappingEntities,
    /// Each chunk targets its own top-level field, so merging only inserts
    /// disjoint subtrees.
    DisjointSiblings,
    /// Every entity in every chunk embeds one identical subtree — the
    /// high-sharing-factor scenario. Baselines deep-copy it; a
    /// structural-sharing document model would reference it.
    RepeatedSubtree,
}

impl MergeVariant {
    pub const ALL: [MergeVariant; 3] = [
        MergeVariant::OverlappingEntities,
        MergeVariant::DisjointSiblings,
        MergeVariant::RepeatedSubtree,
    ];

    pub fn label(self) -> &'static str {
        match self {
            MergeVariant::OverlappingEntities => "overlapping_entities",
            MergeVariant::DisjointSiblings => "disjoint_siblings",
            MergeVariant::RepeatedSubtree => "repeated_subtree",
        }
    }
}

/// Generates the [`CHUNK_COUNT`] chunks for one merge scenario.
pub fn merge_chunks(variant: MergeVariant, size: Size) -> Vec<String> {
    let mut rng = rng_for(variant.label(), size);
    let per_chunk = size.target_bytes() / CHUNK_COUNT;
    match variant {
        MergeVariant::OverlappingEntities => overlapping_entities(&mut rng, per_chunk),
        MergeVariant::DisjointSiblings => disjoint_siblings(&mut rng, per_chunk),
        MergeVariant::RepeatedSubtree => repeated_subtree(&mut rng, per_chunk),
    }
}

fn overlapping_entities(rng: &mut ChaCha8Rng, per_chunk: usize) -> Vec<String> {
    // Same ids in every chunk; each chunk contributes its own field group, so
    // per-entity object size is stable across chunks.
    let entity_count = (per_chunk / 160).max(1);
    (0..CHUNK_COUNT)
        .map(|chunk| {
            let mut out = String::with_capacity(per_chunk + 1024);
            out.push_str("{\"data\":{\"_entities\":[");
            for entity in 0..entity_count {
                if entity > 0 {
                    out.push(',');
                }
                write!(
                    out,
                    "{{\"__typename\":\"Product\",\"id\":\"Product:{entity:06}\",\
                     \"g{chunk}_status\":\"{}\",\"g{chunk}_count\":{},\
                     \"g{chunk}_ratio\":{}.{:03},\
                     \"profile\":{{\"g{chunk}_score\":{},\"g{chunk}_rank\":{}}}}}",
                    if rng.random_bool(0.5) {
                        "ACTIVE"
                    } else {
                        "RETIRED"
                    },
                    rng.random_range(0..10_000u32),
                    rng.random_range(0..10u32),
                    rng.random_range(0..1000u32),
                    rng.random_range(0..100u32),
                    rng.random_range(0..1_000_000u32),
                )
                .expect("writing to String cannot fail");
            }
            out.push_str("]}}");
            out
        })
        .collect()
}

fn disjoint_siblings(rng: &mut ChaCha8Rng, per_chunk: usize) -> Vec<String> {
    (0..CHUNK_COUNT)
        .map(|chunk| {
            let mut out = String::with_capacity(per_chunk + 1024);
            write!(out, "{{\"data\":{{\"group{chunk}\":{{\"items\":[")
                .expect("writing to String cannot fail");
            let mut first = true;
            while out.len() + 5 < per_chunk {
                if !first {
                    out.push(',');
                }
                first = false;
                write!(
                    out,
                    "{{\"id\":{},\"value\":{}.{:02},\"flag\":{}}}",
                    rng.random_range(0..1_000_000u32),
                    rng.random_range(0..1000u32),
                    rng.random_range(0..100u32),
                    rng.random_bool(0.5),
                )
                .expect("writing to String cannot fail");
            }
            out.push_str("]}}}");
            out
        })
        .collect()
}

fn repeated_subtree(rng: &mut ChaCha8Rng, per_chunk: usize) -> Vec<String> {
    // One shared subtree, sized so ~8 entities per chunk embed it.
    let subtree_budget = (per_chunk / 8).max(64);
    let mut shared = String::with_capacity(subtree_budget + 256);
    shared.push_str("{\"specs\":[");
    let mut first = true;
    while shared.len() + 2 < subtree_budget {
        if !first {
            shared.push(',');
        }
        first = false;
        write!(
            shared,
            "{{\"key\":\"spec{}\",\"value\":\"{}\"}}",
            rng.random_range(0..1000u32),
            rng.random_range(0..1_000_000u32),
        )
        .expect("writing to String cannot fail");
    }
    shared.push_str("]}");

    (0..CHUNK_COUNT)
        .map(|chunk| {
            let mut out = String::with_capacity(per_chunk + 1024);
            out.push_str("{\"data\":{\"_entities\":[");
            let mut first = true;
            let mut entity = 0usize;
            while out.len() + 3 < per_chunk {
                if !first {
                    out.push(',');
                }
                first = false;
                write!(
                    out,
                    "{{\"__typename\":\"Product\",\"id\":\"Product:{chunk}-{entity:06}\",\
                     \"details\":{shared}}}"
                )
                .expect("writing to String cannot fail");
                entity += 1;
            }
            out.push_str("]}}");
            out
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunks_parse_and_hit_the_size_target() {
        for variant in MergeVariant::ALL {
            for size in Size::ALL {
                let chunks = merge_chunks(variant, size);
                assert_eq!(chunks.len(), CHUNK_COUNT);
                let total: usize = chunks.iter().map(String::len).sum();
                let target = size.target_bytes() as f64;
                // Upper bound is looser than for single-document fixtures:
                // chunked scenarios have a one-entity-per-chunk floor, which
                // at 1 KiB puts the total ~40% over target.
                assert!(
                    total as f64 >= target * 0.7 && total as f64 <= target * 1.5,
                    "{}/{}: {total} bytes vs {} target",
                    variant.label(),
                    size.label(),
                    size.target_bytes(),
                );
                for chunk in &chunks {
                    serde_json::from_str::<serde_json::Value>(chunk).expect("chunk must parse");
                }
            }
        }
    }

    #[test]
    fn overlapping_chunks_share_entity_ids() {
        let chunks = merge_chunks(MergeVariant::OverlappingEntities, Size::Kb10);
        let ids: Vec<Vec<String>> = chunks
            .iter()
            .map(|chunk| {
                let value: serde_json::Value = serde_json::from_str(chunk).unwrap();
                value["data"]["_entities"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|e| e["id"].as_str().unwrap().to_owned())
                    .collect()
            })
            .collect();
        assert!(ids.iter().all(|chunk_ids| *chunk_ids == ids[0]));
    }
}
