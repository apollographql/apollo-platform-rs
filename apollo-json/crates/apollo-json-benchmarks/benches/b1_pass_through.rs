//! Parse + serialize pass-through — the zero-copy claim.
//!
//! Variants: `zero_mutation` (best case: untouched spans could be emitted
//! verbatim) and `sparse_mutation` (worst case for span invalidation: a
//! handful of fields change between parse and serialize).

mod support;

use std::hint::black_box;

use apollo_json_benchmarks::baselines::{
    ApolloJson, Baseline, SerdeJson, SerdeJsonBytes, SimdJson, SonicRs,
};
use apollo_json_benchmarks::fixtures::{self, Fixture};
use criterion::measurement::WallTime;
use criterion::{
    BatchSize, BenchmarkGroup, BenchmarkId, Criterion, Throughput, criterion_group, criterion_main,
};

fn register<B: Baseline>(
    group: &mut BenchmarkGroup<'_, WallTime>,
    fixtures: &[Fixture],
    mutate: bool,
) {
    for fixture in fixtures {
        support::tune(group, fixture.size);
        group.throughput(Throughput::Bytes(fixture.json.len() as u64));
        let input = fixture.json.as_bytes();
        group.bench_with_input(
            BenchmarkId::new(B::NAME, fixture.id()),
            &input,
            |b, input| {
                b.iter_batched(
                    || input.to_vec(),
                    |buf| {
                        let mut doc = B::parse(buf);
                        if mutate {
                            B::sparse_mutate(&mut doc);
                        }
                        black_box(B::serialize(&doc))
                    },
                    BatchSize::LargeInput,
                );
            },
        );
    }
}

fn benches(c: &mut Criterion) {
    let fixtures = fixtures::matrix();
    for (variant, mutate) in [("zero_mutation", false), ("sparse_mutation", true)] {
        let mut group = c.benchmark_group(format!("b1_pass_through/{variant}"));
        register::<SerdeJson>(&mut group, &fixtures, mutate);
        register::<SerdeJsonBytes>(&mut group, &fixtures, mutate);
        register::<SonicRs>(&mut group, &fixtures, mutate);
        register::<SimdJson>(&mut group, &fixtures, mutate);
        register::<ApolloJson>(&mut group, &fixtures, mutate);
        group.finish();
    }
}

criterion_group!(b1, benches);
criterion_main!(b1);
