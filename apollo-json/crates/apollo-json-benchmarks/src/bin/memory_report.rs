//! Memory profile of the measured stacks via a counting global allocator:
//!
//! - **Parse profile**: peak heap during parse, resident heap after parse,
//!   and allocations per parse across the full fixture matrix.
//!   Peak-vs-resident exposes allocator growth policy; the allocation count
//!   exposes per-value heap traffic (an arena parse allocates O(chunks), a
//!   per-node representation O(containers)).
//! - **Isolated mutation**: heap cost of five field writes on a shared
//!   document such that the original view stays unmodified — the by-value
//!   stacks deep-clone (their isolation mechanism), apollo-json path-copies.
//! - **Merge composition**: heap the eight-chunk merge result owns while
//!   the source chunks stay alive.
//! - **Cache composition**: heap per request of the cache-composition
//!   scenario (fragments from a long-lived cache composed into an output
//!   document), plus the cache bytes the output would pin if the cache were
//!   dropped.
//!
//! ```sh
//! cargo run -p apollo-json-benchmarks --release --bin memory_report
//! ```

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicIsize, Ordering};

use apollo_json_benchmarks::baselines::{
    ApolloJson, Baseline, PathSeg, SerdeJson, SerdeJsonBytes, SimdJson, SonicRs, scalar_leaf_paths,
};
use apollo_json_benchmarks::compose;
use apollo_json_benchmarks::fixtures::{MergeVariant, Shape, Size, generate, merge_chunks};

struct CountingAllocator;

static LIVE: AtomicIsize = AtomicIsize::new(0);
static PEAK: AtomicIsize = AtomicIsize::new(0);
static ALLOCS: AtomicIsize = AtomicIsize::new(0);
static TOTAL: AtomicIsize = AtomicIsize::new(0);

fn on_alloc(size: usize) {
    ALLOCS.fetch_add(1, Ordering::Relaxed);
    TOTAL.fetch_add(size as isize, Ordering::Relaxed);
    let live = LIVE.fetch_add(size as isize, Ordering::Relaxed) + size as isize;
    PEAK.fetch_max(live, Ordering::Relaxed);
}

unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { System.alloc(layout) };
        if !ptr.is_null() {
            on_alloc(layout.size());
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
            LIVE.fetch_sub(layout.size() as isize, Ordering::Relaxed);
            on_alloc(new_size);
        }
        new_ptr
    }
}

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

/// A snapshot of the allocator counters.
#[derive(Clone, Copy)]
struct Counters {
    live: isize,
    allocs: isize,
    total: isize,
}

fn counters() -> Counters {
    Counters {
        live: LIVE.load(Ordering::Relaxed),
        allocs: ALLOCS.load(Ordering::Relaxed),
        total: TOTAL.load(Ordering::Relaxed),
    }
}

/// Peak and resident heap deltas (bytes) and allocation count for parsing
/// `json`.
struct Profile {
    peak: isize,
    resident: isize,
    allocs: isize,
}

fn parse_profile<B: Baseline>(json: &str) -> Profile {
    // Warm up thread-local scratch buffers so they don't count against the
    // measured parse.
    drop(B::parse(json.as_bytes().to_vec()));

    let before = counters();
    PEAK.store(before.live, Ordering::Relaxed);
    let doc = B::parse(json.as_bytes().to_vec());
    let after = counters();
    drop(doc);
    Profile {
        peak: PEAK.load(Ordering::Relaxed) - before.live,
        resident: after.live - before.live,
        // The input buffer handed to parse counts as one of the allocations.
        allocs: after.allocs - before.allocs,
    }
}

/// Heap cost of one measured operation: bytes allocated in total,
/// allocation count, and live-heap growth attributable to what the
/// operation keeps.
struct OpProfile {
    allocated: isize,
    allocs: isize,
    resident: isize,
}

/// Five isolated field writes on a shared document: the by-value stacks
/// deep-clone first (their isolation mechanism), apollo-json takes the
/// copy-on-write path over the shared arena. Asserts the shared view is
/// byte-identical afterwards.
fn isolated_mutation<B: Baseline>(json: &str, paths: &[Vec<PathSeg>]) -> OpProfile {
    let doc = B::parse(json.as_bytes().to_vec());
    let before_bytes = B::serialize(&doc);

    let before = counters();
    let mut copy = doc.clone();
    for path in paths {
        B::write_field(&mut copy, path, "isolated-mutation-value");
    }
    let after = counters();

    assert_eq!(
        B::serialize(&doc),
        before_bytes,
        "{}: the shared view must be unmodified",
        B::NAME
    );
    drop((copy, doc));
    OpProfile {
        allocated: after.total - before.total,
        allocs: after.allocs - before.allocs,
        resident: after.live - before.live,
    }
}

/// The eight-chunk merge while the source chunk documents stay alive:
/// what the composed response owns beyond references to them. The by-value
/// stacks clone the chunks into the fold (their merge consumes documents);
/// apollo-json's clones are refcount bumps and the fold shares subtrees.
fn merge_composition<B: Baseline>(chunks: &[String]) -> OpProfile {
    let docs: Vec<B::Doc> = chunks
        .iter()
        .map(|chunk| B::parse(chunk.clone().into_bytes()))
        .collect();

    let before = counters();
    let composed = B::merge(docs.clone());
    let after = counters();

    drop(composed);
    drop(docs);
    OpProfile {
        allocated: after.total - before.total,
        allocs: after.allocs - before.allocs,
        resident: after.live - before.live,
    }
}

/// One cache-composition request, plus the cache bytes the output pins if
/// the cache is dropped while the output lives on.
struct RequestProfile {
    op: OpProfile,
    pinned: isize,
    cache_resident: isize,
}

fn cache_request<B: Baseline>(
    cached_json: &[String],
    fragments: &[(usize, Vec<PathSeg>)],
    writes: &[Vec<PathSeg>],
) -> RequestProfile {
    let cache_base = counters();
    let cached: Vec<B::Doc> = cached_json
        .iter()
        .map(|json| B::parse(json.clone().into_bytes()))
        .collect();
    let cache_resident = counters().live - cache_base.live;

    // Warm-up request so per-stack lazy scratch does not count.
    drop(B::compose(&cached, fragments));

    let before = counters();
    let mut output = B::compose(&cached, fragments);
    for path in writes {
        B::write_field(&mut output, path, "b6-request-write");
    }
    let serialized = B::serialize(&output);
    let allocated = counters().total - before.total;
    let allocs = counters().allocs - before.allocs;
    drop(serialized);
    let resident = counters().live - before.live;

    // Simulate cache eviction while the output lives on: whatever stays
    // resident beyond the output itself is pinned cache memory.
    drop(cached);
    let pinned = (counters().live - cache_base.live) - resident;
    drop(output);

    RequestProfile {
        op: OpProfile {
            allocated,
            allocs,
            resident,
        },
        pinned,
        cache_resident,
    }
}

fn ratio(bytes: isize, input: usize) -> String {
    format!("{:.2}x", bytes as f64 / input as f64)
}

fn kib(bytes: isize) -> String {
    format!("{:.1} KiB", bytes as f64 / 1024.0)
}

const STACK_NAMES: [&str; 5] = [
    "serde_json",
    "serde_json_bytes",
    "sonic_rs",
    "simd_json",
    "apollo_json",
];

fn print_parse_table() {
    println!("## Parse profile (resident / peak / allocations vs input)");
    println!();
    println!(
        "| fixture | input | {} |",
        STACK_NAMES
            .map(|n| format!("{n} resident / peak / allocs"))
            .join(" | ")
    );
    println!("|---|---|---|---|---|---|---|");
    for shape in Shape::ALL {
        for size in Size::ALL {
            let json = generate(shape, size);
            let profiles = [
                parse_profile::<SerdeJson>(&json),
                parse_profile::<SerdeJsonBytes>(&json),
                parse_profile::<SonicRs>(&json),
                parse_profile::<SimdJson>(&json),
                parse_profile::<ApolloJson>(&json),
            ];
            println!(
                "| {}/{} | {} | {} |",
                shape.label(),
                size.label(),
                json.len(),
                profiles
                    .iter()
                    .map(|p| format!(
                        "{} / {} / {}",
                        ratio(p.resident, json.len()),
                        ratio(p.peak, json.len()),
                        p.allocs,
                    ))
                    .collect::<Vec<_>>()
                    .join(" | ")
            );
        }
    }
}

fn print_op_row(fixture: &str, profiles: &[OpProfile; 5]) {
    println!(
        "| {fixture} | {} |",
        profiles
            .iter()
            .map(|p| format!("{} / {} / {}", kib(p.allocated), p.allocs, kib(p.resident)))
            .collect::<Vec<_>>()
            .join(" | ")
    );
}

fn print_mutation_table() {
    println!("## Isolated sparse mutation on a shared document");
    println!();
    println!(
        "| fixture | {} |",
        STACK_NAMES
            .map(|n| format!("{n} allocated / allocs / resident growth"))
            .join(" | ")
    );
    println!("|---|---|---|---|---|---|");
    for size in [Size::Mb1, Size::Mb10] {
        let json = generate(Shape::EntityHeavy, size);
        let paths = scalar_leaf_paths(&json, 5);
        let profiles = [
            isolated_mutation::<SerdeJson>(&json, &paths),
            isolated_mutation::<SerdeJsonBytes>(&json, &paths),
            isolated_mutation::<SonicRs>(&json, &paths),
            isolated_mutation::<SimdJson>(&json, &paths),
            isolated_mutation::<ApolloJson>(&json, &paths),
        ];
        print_op_row(&format!("entity_heavy/{}", size.label()), &profiles);
    }
}

fn print_merge_table() {
    println!("## Merge composition overhead (chunks stay alive)");
    println!();
    println!(
        "| fixture | {} |",
        STACK_NAMES
            .map(|n| format!("{n} allocated / allocs / resident growth"))
            .join(" | ")
    );
    println!("|---|---|---|---|---|---|");
    for size in [Size::Mb1, Size::Mb10] {
        let chunks = merge_chunks(MergeVariant::OverlappingEntities, size);
        let profiles = [
            merge_composition::<SerdeJson>(&chunks),
            merge_composition::<SerdeJsonBytes>(&chunks),
            merge_composition::<SonicRs>(&chunks),
            merge_composition::<SimdJson>(&chunks),
            merge_composition::<ApolloJson>(&chunks),
        ];
        print_op_row(&format!("overlapping_entities/{}", size.label()), &profiles);
    }
}

fn print_cache_table() {
    for granularity in compose::Fragments::ALL {
        println!("## Cache composition per request ({})", granularity.label());
        println!();
        println!(
            "| cache | {} |",
            STACK_NAMES
                .map(|n| format!("{n} allocated / allocs / output resident / pins if evicted"))
                .join(" | ")
        );
        println!("|---|---|---|---|---|---|");
        for size in [Size::Mb1, Size::Mb10] {
            let cached_json = compose::cached_documents(size);
            let fragments = compose::fragments(&cached_json, granularity);
            let writes = compose::write_paths(granularity);
            let profiles = [
                cache_request::<SerdeJson>(&cached_json, &fragments, &writes),
                cache_request::<SerdeJsonBytes>(&cached_json, &fragments, &writes),
                cache_request::<SonicRs>(&cached_json, &fragments, &writes),
                cache_request::<SimdJson>(&cached_json, &fragments, &writes),
                cache_request::<ApolloJson>(&cached_json, &fragments, &writes),
            ];
            println!(
                "| entity_cache/{} | {} |",
                size.label(),
                profiles
                    .iter()
                    .map(|p| format!(
                        "{} / {} / {} / {} ({:.0}%)",
                        kib(p.op.allocated),
                        p.op.allocs,
                        kib(p.op.resident),
                        kib(p.pinned),
                        100.0 * p.pinned as f64 / p.cache_resident as f64,
                    ))
                    .collect::<Vec<_>>()
                    .join(" | ")
            );
        }
        println!();
    }
}

fn main() {
    print_parse_table();
    println!();
    print_mutation_table();
    println!();
    print_merge_table();
    println!();
    print_cache_table();
}
