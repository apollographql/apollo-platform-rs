//! Spike prototype for the apollo-json parser-foundation evaluation.
//!
//! Demonstrates, against stock `sonic-rs` 0.5.8 from crates.io, the riskiest
//! property the apollo-json design needs from its foundation: a subtree
//! reference held across two documents with the source arena kept alive by
//! refcounting, freed only when the last reference drops, with no per-node
//! destructor traversal.
//!
//! In sonic-rs terms: a parsed document is a tree of nodes bump-allocated in
//! an `Arc<Shared>` arena that also owns the input bytes. Cloning any node
//! that lives in the arena produces a new 16-byte "root handle" `Value` that
//! bumps the arena's `Arc` strong count. That handle is `Send + Sync +
//! 'static` and can be inserted into a different (mutable) document, moved
//! across threads, and serialized after the source document is gone.
//!
//! The tests use a counting global allocator to prove arena liveness
//! behaviorally: live heap bytes stay pinned while the subtree handle exists
//! and are released when it drops.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicIsize, Ordering};

/// Global allocator wrapper that tracks net live heap bytes so tests can
/// observe arena retention and release without access to sonic-rs internals.
struct CountingAllocator;

static LIVE_BYTES: AtomicIsize = AtomicIsize::new(0);

unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { System.alloc(layout) };
        if !ptr.is_null() {
            LIVE_BYTES.fetch_add(layout.size() as isize, Ordering::Relaxed);
        }
        ptr
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) };
        LIVE_BYTES.fetch_sub(layout.size() as isize, Ordering::Relaxed);
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let new_ptr = unsafe { System.realloc(ptr, layout, new_size) };
        if !new_ptr.is_null() {
            LIVE_BYTES.fetch_add(
                new_size as isize - layout.size() as isize,
                Ordering::Relaxed,
            );
        }
        new_ptr
    }
}

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

/// Net live heap bytes at this instant.
pub fn live_heap_bytes() -> isize {
    LIVE_BYTES.load(Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use sonic_rs::{JsonContainerTrait, JsonValueTrait, Value, json};

    use super::live_heap_bytes;

    /// Serializes the tests that assert on global live-heap counts; parallel
    /// allocations from other tests would make the deltas meaningless.
    static HEAP_MEASUREMENT: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// Builds a JSON document with one large subtree under "items" so arena
    /// retention is visible over allocator noise.
    fn large_doc_json() -> String {
        let mut json = String::from(r#"{"meta":{"kind":"fixture"},"items":["#);
        for i in 0..5000 {
            if i > 0 {
                json.push(',');
            }
            json.push_str(&format!(
                r#"{{"id":{i},"name":"entity-{i}","tags":["alpha","beta"]}}"#
            ));
        }
        json.push_str("]}");
        json
    }

    /// The core R2/R3 scenario: a subtree cloned out of document A into
    /// document B stays valid and serializes correctly after A is dropped.
    #[test]
    fn subtree_shared_across_documents_outlives_source() {
        let a: Value = sonic_rs::from_str(r#"{"keep":{"x":[1,2,3],"y":"hello"},"junk":[4,5]}"#)
            .expect("doc A parses");

        // Cloning a node that lives in A's arena yields a new root handle
        // referencing the same arena (one atomic increment, no deep copy).
        let shared = a["keep"].clone();

        let mut b = json!({"before": true});
        b["adopted"] = shared;
        drop(a);

        // B now holds the only reference keeping A's arena alive.
        assert_eq!(b["adopted"]["y"].as_str(), Some("hello"));
        assert_eq!(b["adopted"]["x"].as_array().unwrap().len(), 3);
        let out = sonic_rs::to_string(&b).expect("serializes");
        assert!(out.contains(r#""y":"hello""#));
        assert!(out.contains(r#""x":[1,2,3]"#));
    }

    /// DAG semantics: the same subtree referenced twice serializes twice
    /// (serialized expansion exceeds in-memory size).
    #[test]
    fn shared_subtree_expands_on_serialize() {
        let a: Value = sonic_rs::from_str(r#"{"sub":{"k":"v"}}"#).unwrap();
        let sub = a["sub"].clone();
        drop(a);

        let mut b = json!({});
        b["first"] = sub.clone();
        b["second"] = sub;
        let out = sonic_rs::to_string(&b).unwrap();
        assert_eq!(out.matches(r#"{"k":"v"}"#).count(), 2);
    }

    /// Arena liveness, proven via the counting allocator: dropping the source
    /// document does NOT free the arena while a subtree handle exists;
    /// dropping the handle does.
    #[test]
    fn arena_stays_alive_until_last_subtree_handle_drops() {
        let _guard = HEAP_MEASUREMENT.lock().unwrap();
        let json = large_doc_json();

        // Warm up sonic-rs's thread-local parse scratch buffer so it does not
        // pollute the deltas measured below.
        let warmup: Value = sonic_rs::from_str(&json).unwrap();
        drop(warmup);

        let baseline = live_heap_bytes();

        let a: Value = sonic_rs::from_str(&json).unwrap();
        let after_parse = live_heap_bytes();
        let arena_size = after_parse - baseline;
        // The arena holds the padded input copy plus all nodes; for this
        // fixture that is comfortably over 200 KiB.
        assert!(
            arena_size > 200_000,
            "expected a large arena, got {arena_size} bytes"
        );

        // Hold one leaf-ish subtree (a single ~60-byte entity) from the
        // middle of the document, then drop the document root.
        let one_item = a["items"][2500].clone();
        drop(a);

        let while_pinned = live_heap_bytes();
        assert!(
            while_pinned - baseline > arena_size / 2,
            "arena should stay pinned by the subtree handle: baseline={baseline} \
             after_parse={after_parse} while_pinned={while_pinned}"
        );
        // The handle still reads valid data out of the pinned arena.
        assert_eq!(one_item["id"].as_i64(), Some(2500));
        assert_eq!(one_item["name"].as_str(), Some("entity-2500"));

        drop(one_item);
        let after_release = live_heap_bytes();
        assert!(
            after_release - baseline < arena_size / 10,
            "arena should be freed once the last handle drops: baseline={baseline} \
             after_release={after_release} arena_size={arena_size}"
        );
    }

    /// The wasm-handle requirement shape (R7): the subtree handle is
    /// `Send + 'static`; it can migrate to another thread and be read and
    /// serialized there after the source document was dropped on this thread.
    #[test]
    fn subtree_handle_crosses_threads() {
        let a: Value = sonic_rs::from_str(r#"{"payload":{"n":42,"s":"moved"}}"#).unwrap();
        let handle = a["payload"].clone();
        drop(a);

        let out = std::thread::spawn(move || {
            assert_eq!(handle["n"].as_i64(), Some(42));
            sonic_rs::to_string(&handle).unwrap()
        })
        .join()
        .unwrap();
        assert_eq!(out, r#"{"n":42,"s":"moved"}"#);
    }

    /// Mutation isolation (R5 shape): mutating inside the shared subtree from
    /// document B copies-on-write; document A's view is unaffected.
    #[test]
    fn mutation_in_one_document_does_not_leak_into_the_other() {
        let a: Value = sonic_rs::from_str(r#"{"shared":{"x":1,"y":2}}"#).unwrap();

        let mut b = json!({});
        b["adopted"] = a["shared"].clone();
        b["adopted"]["x"] = json!(99);

        assert_eq!(
            a["shared"]["x"].as_i64(),
            Some(1),
            "A must not observe B's mutation"
        );
        assert_eq!(b["adopted"]["x"].as_i64(), Some(99));
        assert_eq!(b["adopted"]["y"].as_i64(), Some(2));
    }

    /// The execution-merge composition shape: subtrees from three separately
    /// parsed documents (three arenas) composed into one response document.
    /// Each source arena stays alive through the composed document alone,
    /// the composition serializes all three subtrees, and dropping the
    /// composed document releases all three arenas.
    #[test]
    fn three_documents_compose_into_one() {
        let _guard = HEAP_MEASUREMENT.lock().unwrap();
        let json = large_doc_json();
        let warmup: Value = sonic_rs::from_str(&json).unwrap();
        drop(warmup);
        let baseline = live_heap_bytes();

        let sources: Vec<Value> = (0..3).map(|_| sonic_rs::from_str(&json).unwrap()).collect();
        let per_arena = (live_heap_bytes() - baseline) / 3;

        let mut composed = json!({"data": {}});
        for (i, source) in sources.iter().enumerate() {
            composed["data"][format!("subgraph{i}").as_str()] = source["items"][i * 100].clone();
        }
        drop(sources);

        // All three arenas stay pinned by the composed document's references.
        assert!(
            live_heap_bytes() - baseline > per_arena * 2,
            "all source arenas must stay alive through the composition"
        );
        for i in 0..3 {
            let entity = &composed["data"][format!("subgraph{i}").as_str()];
            assert_eq!(entity["id"].as_i64(), Some((i * 100) as i64));
        }
        let out = sonic_rs::to_string(&composed).unwrap();
        assert!(out.contains(r#""name":"entity-0""#));
        assert!(out.contains(r#""name":"entity-100""#));
        assert!(out.contains(r#""name":"entity-200""#));

        drop(composed);
        assert!(
            live_heap_bytes() - baseline < per_arena / 2,
            "dropping the composition must release every source arena"
        );
    }

    /// Mutating a document whose subtree is already shared into a
    /// composition: the composition's view is unaffected (isolation in the
    /// source→composition direction, complementing the test above).
    #[test]
    fn mutating_source_does_not_leak_into_composition() {
        let mut a: Value = sonic_rs::from_str(r#"{"shared":{"x":1,"y":2}}"#).unwrap();

        let mut composed = json!({});
        composed["adopted"] = a["shared"].clone();

        a["shared"]["x"] = json!(42);

        assert_eq!(a["shared"]["x"].as_i64(), Some(42));
        assert_eq!(
            composed["adopted"]["x"].as_i64(),
            Some(1),
            "the composition must not observe the source's mutation"
        );
    }

    /// Byte-identical pass-through for an untouched document (R10 bar), with
    /// raw-number preservation enabled (R6 for numbers).
    #[test]
    fn untouched_document_round_trips_byte_identical_with_rawnumber() {
        let input = r#"{"b":1e2,"a":1.50,"big":9007199254740993,"s":"passé","t":"plain"}"#;
        let mut de = sonic_rs::Deserializer::from_str(input).use_rawnumber();
        let v: Value = de.deserialize().expect("parses");
        let out = sonic_rs::to_string(&v).unwrap();
        // Key order and raw number text survive; escaped strings are
        // re-escaped on output (sonic-rs unescapes "é" to "é" at parse
        // and re-escapes differently), so compare against the expected
        // re-escaped form rather than the exact input.
        assert_eq!(
            out,
            r#"{"b":1e2,"a":1.50,"big":9007199254740993,"s":"passé","t":"plain"}"#
        );
    }

    /// Default (no rawnumber) parse loses non-canonical number formats —
    /// the gap a fork must address for the byte-identical bar.
    #[test]
    fn default_parse_normalizes_numbers() {
        let v: Value = sonic_rs::from_str(r#"[1e2]"#).unwrap();
        assert_eq!(sonic_rs::to_string(&v).unwrap(), "[100.0]");
    }

    /// The dom parse path has no recursion depth cap in sonic-rs 0.5.8:
    /// `Value` parsing takes a recursive fast path with no depth check, so
    /// nesting depth is bounded only by the physical stack. Depth 300 —
    /// beyond the serde-driven path's 255-level limit — parses below on a
    /// thread given a 64 MiB stack, while depth 500 aborts a debug-build
    /// process on a default 2 MiB test thread and depth 2000 overflows even
    /// the 64 MiB thread (debug frames run tens of KiB deep). That unbounded
    /// recursion is the no-recursion/bounded-depth gap a fork must close.
    /// Dropping the parsed document is arena-wide and does not recurse, so
    /// the drop is safe at any depth.
    #[test]
    fn dom_parse_depth_bounded_only_by_stack() {
        let depth = 300;
        let json = format!("{}1{}", "[".repeat(depth), "]".repeat(depth));

        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(move || {
                let v: Value = sonic_rs::from_str(&json).expect("dom path has no depth cap");
                drop(v);
            })
            .unwrap()
            .join()
            .unwrap();
    }
}
