//! Pinning/memory amplification: retain 1% of a parsed entity-heavy
//! document (every 100th entity), drop the document, and measure the heap
//! that stays resident, via a counting global allocator.
//!
//! Rows follow the `b5_pinning/<variant>/<baseline>/<shape>/<size>` ID
//! scheme. The `retain` variant keeps each stack's natural subtree value:
//! deep copies for `simd_json`, input-`Bytes`-sharing values for
//! `serde_json_bytes`, arena-pinning handles for `sonic_rs` and
//! `apollo_json`. The `retain_detach` variant (apollo_json only) runs
//! `detach()` on every retained handle — the required mitigation for
//! retention beyond the request lifecycle.
//!
//! This target reports memory, not time; run it directly (`cargo bench` also
//! executes it) and record the table in `MEMORY.md`.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicIsize, Ordering};

use apollo_json_benchmarks::baselines::{
    ApolloJson, Baseline, SerdeJson, SerdeJsonBytes, SimdJson, SonicRs,
};
use apollo_json_benchmarks::fixtures::{Shape, Size, generate};

struct CountingAllocator;

static LIVE: AtomicIsize = AtomicIsize::new(0);

unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { System.alloc(layout) };
        if !ptr.is_null() {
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

/// Every how-many-th entity is retained (1% of the document).
const RETAIN_EVERY: usize = 100;

struct Row {
    id: String,
    input: usize,
    retained_count: usize,
    /// Serialized size of the retained subtrees.
    retained_bytes: usize,
    /// Heap still live after the document dropped.
    resident: isize,
}

impl Row {
    fn print(&self) {
        let amplification = self.resident as f64 / (self.retained_bytes.max(1)) as f64;
        println!(
            "| {} | {} | {} ({} entities) | {} | {:.1}x |",
            self.id,
            self.input,
            self.retained_bytes,
            self.retained_count,
            self.resident,
            amplification,
        );
    }
}

/// Runs one retention scenario: parse, retain every 100th entity via
/// `retain`, measure the serialized size of the retained values via
/// `serialized`, drop the document, and report what stays live.
fn scenario<B: Baseline, R>(
    variant: &str,
    size: Size,
    json: &str,
    entity_count: usize,
    retain: impl Fn(&B::Doc, usize) -> R,
    serialized: impl Fn(&R) -> usize,
) -> Row {
    // Warm up thread-local scratch so it does not count against the run.
    drop(B::parse(json.as_bytes().to_vec()));

    let baseline = live();
    let doc = B::parse(json.as_bytes().to_vec());
    let retained: Vec<R> = (0..entity_count)
        .step_by(RETAIN_EVERY)
        .map(|i| retain(&doc, i))
        .collect();
    drop(doc);
    let resident = live() - baseline;

    let retained_bytes = retained.iter().map(&serialized).sum();
    Row {
        id: format!(
            "b5_pinning/{variant}/{}/entity_heavy/{}",
            B::NAME,
            size.label()
        ),
        input: json.len(),
        retained_count: retained.len(),
        retained_bytes,
        resident,
    }
}

fn entity_count(json: &str) -> usize {
    let value: serde_json::Value = serde_json::from_str(json).expect("fixture parses");
    value["data"]["_entities"]
        .as_array()
        .expect("entity fixture shape")
        .len()
}

fn main() {
    println!("| scenario | input | retained (serialized) | resident after drop | amplification |");
    println!("|---|---|---|---|---|");
    for size in [Size::Kb100, Size::Mb1, Size::Mb10] {
        let json = generate(Shape::EntityHeavy, size);
        let count = entity_count(&json);

        scenario::<SerdeJson, _>(
            "retain",
            size,
            &json,
            count,
            |doc, i| doc["data"]["_entities"][i].clone(),
            |v| serde_json::to_vec(v).expect("serializes").len(),
        )
        .print();

        scenario::<SerdeJsonBytes, _>(
            "retain",
            size,
            &json,
            count,
            |doc, i| doc["data"]["_entities"][i].clone(),
            |v| serde_json::to_vec(v).expect("serializes").len(),
        )
        .print();

        scenario::<SonicRs, _>(
            "retain",
            size,
            &json,
            count,
            |doc, i| doc["data"]["_entities"][i].clone(),
            |v| sonic_rs::to_vec(v).expect("serializes").len(),
        )
        .print();

        scenario::<SimdJson, _>(
            "retain",
            size,
            &json,
            count,
            |doc, i| {
                use simd_json::prelude::*;
                doc.get("data")
                    .and_then(|d| d.get("_entities"))
                    .and_then(|e| e.get_idx(i))
                    .expect("entity exists")
                    .clone()
            },
            |v| {
                use simd_json::prelude::*;
                let mut out = Vec::new();
                v.write(&mut out).expect("serializes");
                out.len()
            },
        )
        .print();

        scenario::<ApolloJson, _>(
            "retain",
            size,
            &json,
            count,
            |doc, i| {
                doc.root_handle()
                    .get("data")
                    .and_then(|d| d.get("_entities"))
                    .and_then(|e| e.index(i))
                    .expect("entity exists")
            },
            |handle| handle.to_vec().len(),
        )
        .print();

        scenario::<ApolloJson, _>(
            "retain_detach",
            size,
            &json,
            count,
            |doc, i| {
                doc.root_handle()
                    .get("data")
                    .and_then(|d| d.get("_entities"))
                    .and_then(|e| e.index(i))
                    .expect("entity exists")
                    .detach()
            },
            |detached| detached.to_vec().len(),
        )
        .print();
    }
}
