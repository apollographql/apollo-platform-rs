//! B5 slot — pinning/memory amplification: retain 1% of parsed data and
//! measure resident amplification with and without `detach()` (R2's accepted
//! consequence).
//!
//! The benchmark body requires apollo-json's arena-backed documents and its
//! `detach()`/`compact()` API, neither of which exists yet. The retention
//! scenario will sample every 100th entity from the entity-heavy fixtures
//! that `apollo_json_benchmarks::fixtures` already generates, comparing
//! resident set size while the parent documents are dropped.

use apollo_json_benchmarks::fixtures::{Shape, Size};

fn main() {
    let fixture = apollo_json_benchmarks::fixtures::generate(Shape::EntityHeavy, Size::Mb1);
    eprintln!(
        "B5 (pinning/memory amplification) is a harness slot: the benchmark body lands with \
         the apollo-json crate's detach()/compact(). Fixture matrix is ready (sample: \
         entity_heavy/1MB, {} bytes).",
        fixture.len()
    );
}
