//! Structure-aware fuzzing of the sharing and mutation API: the input is a
//! script of operations over a pool of documents — parse, share fragments,
//! edit through builders and cursors, merge, detach, compact, serialize,
//! drop — applied in arbitrary order.
//!
//! Invariants checked after every operation:
//! - no operation panics;
//! - every document in the pool still serializes to the bytes recorded when
//!   it was created (mutation isolation: edits produce new documents and
//!   never disturb existing ones);
//! - detach/into_self_contained preserve bytes and produce self-contained
//!   documents;
//! - streaming and buffered serialization agree.

#![no_main]

use apollo_json::{
    Document, DocumentBuilder, NewValue, NodeHandle, ParseBuffers, ParseOptions, PathSegment,
    ValueMut,
};
use arbitrary::Arbitrary;
use libfuzzer_sys::fuzz_target;

const SLOTS: usize = 8;
/// Sharing the same subtree twice per op can double serialized size per
/// step; documents past this expansion are dropped instead of stored so the
/// pool cannot grow exponentially.
const MAX_DOC_BYTES: usize = 64 << 10;

const SEEDS: [&[u8]; 6] = [
    br#"{"data":{"_entities":[{"id":"1","a":1},{"id":"2","a":2}]}}"#,
    br#"[1,2.5,"x",null,true,{"k":"v"},[]]"#,
    br#"{"a":{"b":{"c":{"d":[0,{"e":1}]}}}}"#,
    br#"{"wide":{"k0":0,"k1":1,"k2":2,"k3":3,"k4":4,"k5":5,"k6":6,"k7":7}}"#,
    br#"[[[[[[["deep"]]]]]]]"#,
    br#"{"nums":[0,-1,1e2,3.14159265358979,9007199254740993,1e999999]}"#,
];

#[derive(Arbitrary, Debug)]
enum Op {
    Parse { slot: u8, seed: u8 },
    Recycle { slot: u8 },
    Share { src: u8, path_sel: u16, dst: u8 },
    Edit { src: u8, dst: u8, edits: Vec<Edit> },
    Merge { target: u8, source: u8, dst: u8 },
    Detach { src: u8, path_sel: u16, dst: u8 },
    SelfContain { slot: u8 },
    Serialize { slot: u8 },
    Drop { slot: u8 },
}

#[derive(Arbitrary, Debug)]
enum Edit {
    Set { path_sel: u16, value_sel: u8 },
    Remove { path_sel: u16 },
    Push { path_sel: u16, value_sel: u8 },
    CursorSet { path_sel: u16, value_sel: u8 },
}

/// A pool entry: the document and the bytes it serialized to when stored.
type Entry = (Document, Vec<u8>);

fn options() -> ParseOptions {
    ParseOptions::default()
        .with_max_arena_bytes(1 << 20)
        .with_max_depth(64)
}

/// Deterministic walk to a handle: each step consumes two selector bits to
/// decide whether to stop and the rest to pick a child.
fn handle_at(doc: &Document, mut sel: u16) -> NodeHandle {
    let mut handle = doc.root_handle();
    for _ in 0..8 {
        if sel & 0x03 == 0 {
            break;
        }
        sel = sel.rotate_right(2);
        let value = handle.value();
        let next = match value.len() {
            Some(len) if len > 0 => {
                let index = sel as usize % len;
                match value.member_at(index) {
                    Some((key, _)) => handle.get(&key),
                    None => handle.index(index),
                }
            }
            _ => break,
        };
        match next {
            Some(next) => handle = next,
            None => break,
        }
    }
    handle
}

/// A path of owned segments derived from the selector, for mutation ops.
/// Unlike [`handle_at`] it does not stay on the document — arbitrary paths
/// exercising `PathNotFound` are intended.
fn path_from(sel: u16) -> Vec<(bool, usize, String)> {
    let mut path = Vec::new();
    let mut s = sel;
    for _ in 0..(sel & 0x03) {
        s = s.rotate_right(3);
        if s & 1 == 0 {
            path.push((true, 0, format!("k{}", s as usize % 9)));
        } else {
            path.push((false, s as usize % 5, String::new()));
        }
    }
    path
}

fn segments(path: &[(bool, usize, String)]) -> Vec<PathSegment<'_>> {
    path.iter()
        .map(|(is_key, index, key)| {
            if *is_key {
                PathSegment::Key(key)
            } else {
                PathSegment::Index(*index)
            }
        })
        .collect()
}

/// Chains cursors down `segs`; `None` when any step fails to resolve.
fn navigate<'b>(
    builder: &'b mut DocumentBuilder,
    segs: &[PathSegment<'_>],
) -> Option<ValueMut<'b>> {
    let (first, rest) = segs.split_first()?;
    let mut cursor = builder.get_mut(*first).ok()?;
    for seg in rest {
        cursor = cursor.get_mut(*seg).ok()?;
    }
    Some(cursor)
}

fn value_for(sel: u8) -> NewValue {
    match sel % 5 {
        0 => NewValue::Null,
        1 => NewValue::Bool(sel & 0x80 != 0),
        2 => NewValue::Int(i64::from(sel) - 128),
        3 => NewValue::Float(f64::from(sel) / 8.0),
        _ => NewValue::String(format!("v{sel}")),
    }
}

fn store(pool: &mut [Option<Entry>], slot: u8, doc: Document) {
    let bytes = doc.to_vec();
    if bytes.len() <= MAX_DOC_BYTES {
        pool[slot as usize % SLOTS] = Some((doc, bytes));
    }
}

fn get(pool: &[Option<Entry>], slot: u8) -> Option<&Entry> {
    pool[slot as usize % SLOTS].as_ref()
}

/// The core invariant: every pooled document still serializes to the bytes
/// recorded when it was stored.
fn check_pool(pool: &[Option<Entry>]) {
    for entry in pool.iter().flatten() {
        assert_eq!(
            entry.0.to_vec(),
            entry.1,
            "a stored document changed underneath us"
        );
    }
}

fuzz_target!(|ops: Vec<Op>| {
    let mut pool: Vec<Option<Entry>> = (0..SLOTS).map(|_| None).collect();
    let mut buffers = ParseBuffers::new();

    for op in ops {
        match op {
            Op::Parse { slot, seed } => {
                let json = SEEDS[seed as usize % SEEDS.len()].to_vec();
                let doc = Document::parse_with_buffers(json, &options(), &mut buffers)
                    .expect("seeds parse");
                store(&mut pool, slot, doc);
            }
            // Recycling must never disturb other documents: the arena is
            // reclaimed only when the slot held the last reference.
            Op::Recycle { slot } => {
                if let Some((doc, _)) = pool[slot as usize % SLOTS].take() {
                    doc.recycle(&mut buffers);
                }
            }
            Op::Share { src, path_sel, dst } => {
                let Some((doc, _)) = get(&pool, src) else {
                    continue;
                };
                let handle = handle_at(doc, path_sel);
                let fragment = handle.to_vec();
                let mut builder = DocumentBuilder::new();
                builder.set("a", handle.clone()).expect("root is an object");
                builder.set("b", handle).expect("root is an object");
                let composed = builder.seal();
                // Both references expand to the fragment's exact bytes.
                let root = composed.root();
                for member in ["a", "b"] {
                    assert_eq!(
                        root.get(member).expect("member exists").to_vec(),
                        fragment,
                        "shared fragment must serialize identically"
                    );
                }
                store(&mut pool, dst, composed);
            }
            Op::Edit { src, dst, edits } => {
                let Some((doc, _)) = get(&pool, src) else {
                    continue;
                };
                // The clone keeps the source in the pool: the global check
                // then proves the edits never leak into it.
                let mut builder = doc.clone().edit();
                for edit in edits {
                    match edit {
                        Edit::Set {
                            path_sel,
                            value_sel,
                        } => {
                            let path = path_from(path_sel);
                            let _ = builder.set_path(&segments(&path), value_for(value_sel));
                        }
                        Edit::Remove { path_sel } => {
                            let path = path_from(path_sel);
                            let _ = builder.remove_path(&segments(&path));
                        }
                        Edit::Push {
                            path_sel,
                            value_sel,
                        } => {
                            let path = path_from(path_sel);
                            let _ = builder.push_path(&segments(&path), value_for(value_sel));
                        }
                        Edit::CursorSet {
                            path_sel,
                            value_sel,
                        } => {
                            let path = path_from(path_sel);
                            if let Some(mut cursor) = navigate(&mut builder, &segments(&path)) {
                                let _ = cursor.set("cursor", value_for(value_sel));
                            }
                        }
                    }
                }
                store(&mut pool, dst, builder.seal());
            }
            Op::Merge {
                target,
                source,
                dst,
            } => {
                let (Some((target_doc, _)), Some((source_doc, _))) =
                    (get(&pool, target), get(&pool, source))
                else {
                    continue;
                };
                let source_doc = source_doc.clone();
                let mut builder = target_doc.clone().edit();
                builder.merge(&source_doc);
                store(&mut pool, dst, builder.seal());
            }
            Op::Detach { src, path_sel, dst } => {
                let Some((doc, _)) = get(&pool, src) else {
                    continue;
                };
                let handle = handle_at(doc, path_sel);
                let fragment = handle.to_vec();
                let detached = handle.detach();
                assert!(detached.is_self_contained());
                assert_eq!(detached.to_vec(), fragment, "detach must preserve bytes");
                store(&mut pool, dst, detached);
            }
            Op::SelfContain { slot } => {
                let Some((doc, bytes)) = get(&pool, slot) else {
                    continue;
                };
                let (doc, bytes) = (doc.clone(), bytes.clone());
                let contained = doc.into_self_contained();
                assert!(contained.is_self_contained());
                assert_eq!(contained.to_vec(), bytes, "compaction must preserve bytes");
                pool[slot as usize % SLOTS] = Some((contained, bytes));
            }
            Op::Serialize { slot } => {
                let Some((doc, bytes)) = get(&pool, slot) else {
                    continue;
                };
                assert_eq!(&doc.to_vec(), bytes);
                let streamed: Vec<u8> = doc
                    .clone()
                    .into_chunks(1 + slot as usize * 13)
                    .flat_map(|chunk| chunk.to_vec())
                    .collect();
                assert_eq!(&streamed, bytes, "streaming must agree with to_vec");
                let mut written = Vec::new();
                doc.write_to(&mut written).expect("Vec write cannot fail");
                assert_eq!(&written, bytes, "write_to must agree with to_vec");
            }
            Op::Drop { slot } => {
                pool[slot as usize % SLOTS] = None;
            }
        }
        check_pool(&pool);
    }
});
