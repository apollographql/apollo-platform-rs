//! Conversion to/from the router's legacy `serde_json_bytes::Value` — the
//! lazy-conversion boundary tax.
//!
//! For sonic-rs and simd-json the conversion goes through their serde
//! bridges (a single walk, no intermediate bytes). For the
//! `serde_json_bytes` baseline it is a deep clone — the cost of handing a
//! plugin an owned copy today.

mod support;

use std::hint::black_box;

use apollo_json_benchmarks::baselines::{
    ApolloJson, Baseline, SerdeJson, SerdeJsonBytes, SimdJson, SonicRs,
};
use apollo_json_benchmarks::fixtures::{self, Fixture};
use criterion::measurement::WallTime;
use criterion::{
    BenchmarkGroup, BenchmarkId, Criterion, Throughput, criterion_group, criterion_main,
};

fn register_to_legacy<B: Baseline>(group: &mut BenchmarkGroup<'_, WallTime>, fixtures: &[Fixture]) {
    for fixture in fixtures {
        support::tune(group, fixture.size);
        group.throughput(Throughput::Bytes(fixture.json.len() as u64));
        let doc = B::parse(fixture.json.clone().into_bytes());
        group.bench_with_input(BenchmarkId::new(B::NAME, fixture.id()), &doc, |b, doc| {
            b.iter(|| black_box(B::to_legacy(black_box(doc))));
        });
    }
}

fn register_from_legacy<B: Baseline>(
    group: &mut BenchmarkGroup<'_, WallTime>,
    fixtures: &[Fixture],
) {
    for fixture in fixtures {
        support::tune(group, fixture.size);
        group.throughput(Throughput::Bytes(fixture.json.len() as u64));
        let legacy = SerdeJsonBytes::parse(fixture.json.clone().into_bytes());
        group.bench_with_input(
            BenchmarkId::new(B::NAME, fixture.id()),
            &legacy,
            |b, legacy| {
                b.iter(|| black_box(B::from_legacy(black_box(legacy))));
            },
        );
    }
}

fn benches(c: &mut Criterion) {
    let fixtures = fixtures::matrix();

    let mut group = c.benchmark_group("b4_convert/to_legacy");
    register_to_legacy::<SerdeJson>(&mut group, &fixtures);
    register_to_legacy::<SerdeJsonBytes>(&mut group, &fixtures);
    register_to_legacy::<SonicRs>(&mut group, &fixtures);
    register_to_legacy::<SimdJson>(&mut group, &fixtures);
    register_to_legacy::<ApolloJson>(&mut group, &fixtures);
    group.finish();

    let mut group = c.benchmark_group("b4_convert/from_legacy");
    register_from_legacy::<SerdeJson>(&mut group, &fixtures);
    register_from_legacy::<SerdeJsonBytes>(&mut group, &fixtures);
    register_from_legacy::<SonicRs>(&mut group, &fixtures);
    register_from_legacy::<SimdJson>(&mut group, &fixtures);
    register_from_legacy::<ApolloJson>(&mut group, &fixtures);
    group.finish();
}

criterion_group!(b4, benches);
criterion_main!(b4);
