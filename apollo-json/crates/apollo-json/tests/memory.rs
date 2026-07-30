//! Arena-liveness behavior, observed through a counting global allocator:
//! sharing pins whole arenas, dropping the last handle frees them, and
//! `detach()` severs the pin.

// The assertions here are deltas of global live-heap counts. Miri's
// allocation behavior (its own base allocations, no real `realloc` growth
// pattern) makes those deltas meaningless, so this suite is native-only;
// Miri covers the same code paths through the other suites.
#![cfg(not(miri))]

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicIsize, Ordering};

use apollo_json::{Document, DocumentBuilder, NewValue, PathSegment};

struct CountingAllocator;

static LIVE: AtomicIsize = AtomicIsize::new(0);
static ALLOCS: AtomicIsize = AtomicIsize::new(0);

unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { System.alloc(layout) };
        if !ptr.is_null() {
            ALLOCS.fetch_add(1, Ordering::Relaxed);
            LIVE.fetch_add(layout.size() as isize, Ordering::Relaxed);
        }
        ptr
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) };
        LIVE.fetch_sub(layout.size() as isize, Ordering::Relaxed);
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let new_ptr = unsafe { System.realloc(ptr, layout, new_size) };
        if !new_ptr.is_null() {
            LIVE.fetch_add(
                new_size as isize - layout.size() as isize,
                Ordering::Relaxed,
            );
        }
        new_ptr
    }
}

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

fn live() -> isize {
    LIVE.load(Ordering::Relaxed)
}

/// Serializes the tests that assert on global live-heap counts; parallel
/// allocations from other tests would make the deltas meaningless.
static HEAP_MEASUREMENT: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// A document with one large entity list so arena retention is visible over
/// allocator noise.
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

fn parse(json: &str) -> Document {
    Document::parse(json.as_bytes().to_vec()).expect("test document parses")
}

/// Dropping the source document does not free the arena while a subtree
/// handle exists; dropping the handle does.
#[test]
fn arena_stays_alive_until_last_subtree_handle_drops() {
    let _guard = HEAP_MEASUREMENT.lock().unwrap();
    let json = large_doc_json();
    let baseline = live();

    let doc = parse(&json);
    let arena_size = live() - baseline;
    assert!(
        arena_size > 200_000,
        "expected a large arena, got {arena_size} bytes"
    );

    // Hold one ~60-byte entity from the middle, then drop the document.
    let one_item = doc
        .root_handle()
        .get("items")
        .and_then(|items| items.index(2500))
        .expect("entity exists");
    drop(doc);

    let while_pinned = live() - baseline;
    assert!(
        while_pinned > arena_size / 2,
        "arena should stay pinned by the subtree handle: \
         arena_size={arena_size} while_pinned={while_pinned}"
    );
    assert_eq!(
        one_item.value().get("id").and_then(|v| v.as_i64()),
        Some(2500)
    );

    drop(one_item);
    let after_release = live() - baseline;
    assert!(
        after_release < arena_size / 10,
        "arena should be freed once the last handle drops: \
         arena_size={arena_size} after_release={after_release}"
    );
}

/// `detach()` copies the subtree into a minimal arena and releases the
/// source arena, while preserving the serialized bytes.
#[test]
fn detach_severs_the_arena_pin() {
    let _guard = HEAP_MEASUREMENT.lock().unwrap();
    let json = large_doc_json();
    let baseline = live();

    let doc = parse(&json);
    let arena_size = live() - baseline;
    let handle = doc
        .root_handle()
        .get("items")
        .and_then(|items| items.index(2500))
        .expect("entity exists");
    let expected = handle.to_vec();

    let detached = handle.detach();
    drop((handle, doc));

    let after_detach = live() - baseline;
    assert!(
        after_detach < arena_size / 10,
        "detach must release the source arena: \
         arena_size={arena_size} after_detach={after_detach}"
    );
    assert_eq!(detached.to_vec(), expected, "detach preserves bytes");
}

/// A composition of three source documents keeps all three arenas alive and
/// releases them together when it drops.
#[test]
fn composition_pins_and_releases_all_source_arenas() {
    let _guard = HEAP_MEASUREMENT.lock().unwrap();
    let json = large_doc_json();
    let baseline = live();

    let sources: Vec<Document> = (0..3).map(|_| parse(&json)).collect();
    let per_arena = (live() - baseline) / 3;

    let mut builder = DocumentBuilder::new();
    for (i, source) in sources.iter().enumerate() {
        let entity = source
            .root_handle()
            .get("items")
            .and_then(|items| items.index(i * 100))
            .expect("entity exists");
        builder
            .set_path(
                &[PathSegment::Key(&format!("subgraph{i}"))],
                NewValue::Node(entity),
            )
            .expect("path resolves");
    }
    let composed = builder.seal();
    drop(sources);

    assert!(
        live() - baseline > per_arena * 2,
        "all source arenas must stay alive through the composition"
    );
    let out = String::from_utf8(composed.to_vec()).unwrap();
    for i in 0..3 {
        assert!(
            out.contains(&format!(r#""name":"entity-{}""#, i * 100)),
            "{out}"
        );
    }

    drop(composed);
    assert!(
        live() - baseline < per_arena / 2,
        "dropping the composition must release every source arena"
    );
}

/// Steady-state recycled parses allocate almost nothing: after a warm-up
/// cycle, a parse costs the document's `Arc` plus the parser stack, while
/// a fresh parse allocates dozens of chunks and scratch buffers.
#[test]
fn recycled_parses_reach_allocation_steady_state() {
    use apollo_json::{ParseBuffers, ParseOptions};

    let _guard = HEAP_MEASUREMENT.lock().unwrap();
    let json = large_doc_json();
    let options = ParseOptions::default();
    const ROUNDS: isize = 5;

    // Inputs are pre-cloned so the measurement sees only the parses.
    let mut inputs: Vec<Vec<u8>> = (0..ROUNDS).map(|_| json.clone().into_bytes()).collect();

    let before = ALLOCS.load(Ordering::Relaxed);
    for input in inputs.drain(..) {
        drop(Document::parse(input).expect("fixture parses"));
    }
    let fresh_per_parse = (ALLOCS.load(Ordering::Relaxed) - before) / ROUNDS;

    let mut buffers = ParseBuffers::new();
    let mut inputs: Vec<Vec<u8>> = (0..ROUNDS + 1).map(|_| json.clone().into_bytes()).collect();
    // Warm-up parse fills the buffers.
    Document::parse_with_buffers(inputs.pop().expect("warm-up input"), &options, &mut buffers)
        .expect("fixture parses")
        .recycle(&mut buffers);

    let before = ALLOCS.load(Ordering::Relaxed);
    for input in inputs.drain(..) {
        let doc = Document::parse_with_buffers(input, &options, &mut buffers).expect("parses");
        assert!(doc.recycle(&mut buffers));
    }
    let recycled_per_parse = (ALLOCS.load(Ordering::Relaxed) - before) / ROUNDS;

    assert!(
        fresh_per_parse >= 20,
        "expected a fresh parse to allocate chunks and scratch, got {fresh_per_parse}"
    );
    assert!(
        recycled_per_parse <= 8,
        "steady-state recycled parses should be nearly allocation-free, \
         got {recycled_per_parse} (fresh: {fresh_per_parse})"
    );
}

/// The retention boundary: already-self-contained documents pass through
/// without a single allocation; compositions compact into an arena that
/// pins nothing, releasing every source arena.
#[test]
fn into_self_contained_is_the_retention_boundary() {
    let _guard = HEAP_MEASUREMENT.lock().unwrap();
    let json = large_doc_json();
    let baseline = live();

    // A parsed document owns everything it references: identity, for free.
    let doc = parse(&json);
    assert!(doc.is_self_contained());
    let allocs_before = ALLOCS.load(Ordering::Relaxed);
    let doc = doc.into_self_contained();
    assert_eq!(
        ALLOCS.load(Ordering::Relaxed) - allocs_before,
        0,
        "the no-op path must not allocate"
    );

    // A composition pins its sources until it crosses the boundary.
    let mut builder = DocumentBuilder::new();
    builder
        .set_path(
            &[PathSegment::Key("kept")],
            NewValue::Node(
                doc.root_handle()
                    .get("items")
                    .and_then(|items| items.index(2500))
                    .expect("entity exists"),
            ),
        )
        .expect("path resolves");
    let composed = builder.seal();
    assert!(!composed.is_self_contained());
    let expected = composed.to_vec();

    let retained = composed.into_self_contained();
    drop(doc);

    assert!(retained.is_self_contained());
    assert_eq!(retained.to_vec(), expected, "compaction preserves bytes");
    let after = live() - baseline;
    assert!(
        after < 50_000,
        "the source arena must be released once the boundary is crossed: {after} bytes live"
    );
}
