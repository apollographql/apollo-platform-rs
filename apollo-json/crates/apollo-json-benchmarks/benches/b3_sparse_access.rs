//! B3 slot — sparse field access (plugin-style read/modify of a handful of
//! fields), the COW cost model that feeds the wasm handle-vs-bulk crossover.
//!
//! The benchmark body requires the apollo-json document model (COW
//! path-copying vs unique in-place mutation), which does not exist yet. The
//! fixtures it will run on are already produced by
//! `apollo_json_benchmarks::fixtures` — the same matrix B1 uses, written to
//! disk by the `generate_fixtures` binary for the downstream wasm spike.

use apollo_json_benchmarks::fixtures::{Shape, Size};

fn main() {
    // Keep the fixture wiring honest: the documents the future body will
    // measure must generate.
    let fixture = apollo_json_benchmarks::fixtures::generate(Shape::EntityHeavy, Size::Kb10);
    eprintln!(
        "B3 (sparse field access) is a harness slot: the benchmark body lands with the \
         apollo-json crate. Fixture matrix is ready (sample: entity_heavy/10KB, {} bytes).",
        fixture.len()
    );
}
