//! Memory profile of the measured stacks: peak heap during parse, resident
//! heap after parse, and the number of heap allocations per parse, per
//! fixture, via a counting global allocator.
//!
//! Peak-vs-resident exposes allocator growth policy: an arena that doubles
//! its chunk size on exhaustion shows peak and resident far above document
//! need on large documents, where a per-node allocator tracks it closely.
//! The allocation count exposes per-value heap traffic: an arena parse
//! should allocate O(chunks), a per-node representation O(containers).
//!
//! ```sh
//! cargo run -p apollo-json-benchmarks --release --bin memory_report
//! ```

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicIsize, Ordering};

use apollo_json_benchmarks::baselines::{ApolloJson, Baseline, SerdeJsonBytes, SimdJson, SonicRs};
use apollo_json_benchmarks::fixtures::{Shape, Size, generate};

struct CountingAllocator;

static LIVE: AtomicIsize = AtomicIsize::new(0);
static PEAK: AtomicIsize = AtomicIsize::new(0);
static ALLOCS: AtomicIsize = AtomicIsize::new(0);

fn on_alloc(size: usize) {
    ALLOCS.fetch_add(1, Ordering::Relaxed);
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

/// Peak and resident heap deltas (bytes) and allocation count for parsing
/// `json`.
struct Profile {
    peak: isize,
    resident: isize,
    allocs: isize,
}

fn profile<B: Baseline>(json: &str) -> Profile {
    // Warm up thread-local scratch buffers so they don't count against the
    // measured parse.
    drop(B::parse(json.as_bytes().to_vec()));

    let baseline = LIVE.load(Ordering::Relaxed);
    PEAK.store(baseline, Ordering::Relaxed);
    let allocs_before = ALLOCS.load(Ordering::Relaxed);
    let doc = B::parse(json.as_bytes().to_vec());
    let resident = LIVE.load(Ordering::Relaxed) - baseline;
    let peak = PEAK.load(Ordering::Relaxed) - baseline;
    // The input buffer handed to parse counts as one of the allocations.
    let allocs = ALLOCS.load(Ordering::Relaxed) - allocs_before;
    drop(doc);
    Profile {
        peak,
        resident,
        allocs,
    }
}

fn ratio(bytes: isize, input: usize) -> String {
    format!("{:.2}x", bytes as f64 / input as f64)
}

fn main() {
    println!(
        "| fixture | input | {} |",
        ["serde_json_bytes", "sonic_rs", "simd_json", "apollo_json"]
            .map(|n| format!("{n} resident / peak / allocs"))
            .join(" | ")
    );
    println!("|---|---|---|---|---|---|");
    for shape in Shape::ALL {
        for size in Size::ALL {
            let json = generate(shape, size);
            let profiles = [
                profile::<SerdeJsonBytes>(&json),
                profile::<SonicRs>(&json),
                profile::<SimdJson>(&json),
                profile::<ApolloJson>(&json),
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
