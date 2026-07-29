//! Chunk-level vs whole-arena refcounting under the pinning scenario:
//! retain ~1% of each fixture document, report pinned residency and
//! refcount-bookkeeping volume for each granularity.

use apollo_json_benchmarks::fixtures::{Shape, Size, generate};
use apollo_json_ownership_spike::arena_model::{
    pin_chunked, pin_whole_arena, select_retained, simulate,
};

const CHUNK_SIZES: [usize; 3] = [16 * 1024, 64 * 1024, 256 * 1024];

fn main() {
    println!(
        "| fixture | arena bytes | retained | whole-arena pin (ampl) | {} | rc targets (64K) |",
        CHUNK_SIZES
            .map(|c| format!("{}K chunks pin (ampl)", c / 1024))
            .join(" | ")
    );
    println!("|---|---|---|---|{}|---|", "---|".repeat(CHUNK_SIZES.len()));
    // String-heavy shapes have no entity-sized containers to retain — the
    // retain-1% scenario does not apply to them — so they are excluded.
    for shape in [
        Shape::EntityHeavy,
        Shape::ListHeavy,
        Shape::DeeplyNested,
        Shape::WideObject,
        Shape::NumberHeavy,
    ] {
        for size in [Size::Kb100, Size::Mb1, Size::Mb10] {
            let json = generate(shape, size);
            let layout = simulate(&json);
            let retained = select_retained(&layout, 0.01);
            let whole = pin_whole_arena(&layout, &retained);
            let chunked: Vec<_> = CHUNK_SIZES
                .iter()
                .map(|&c| pin_chunked(&retained, c))
                .collect();
            println!(
                "| {}/{} | {} | {} ({} subtrees) | {} ({:.0}x) | {} | {} |",
                shape.label(),
                size.label(),
                layout.total_bytes(),
                whole.retained_bytes,
                retained.len(),
                whole.pinned_bytes,
                whole.amplification(),
                chunked
                    .iter()
                    .map(|p| format!("{} ({:.1}x)", p.pinned_bytes, p.amplification()))
                    .collect::<Vec<_>>()
                    .join(" | "),
                chunked[1].refcount_targets,
            );
        }
    }
}
