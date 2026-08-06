//! Parse and serialize measured separately, so the pass-through numbers in
//! `b1_pass_through` can be attributed to one side or the other — the parse
//! gap against the raw SIMD parsers vs the serialize side, where verbatim
//! span emission is expected to win.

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

fn register_parse<B: Baseline>(group: &mut BenchmarkGroup<'_, WallTime>, fixtures: &[Fixture]) {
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
                    |buf| black_box(B::parse(buf)),
                    BatchSize::LargeInput,
                );
            },
        );
    }
}

fn register_serialize<B: Baseline>(group: &mut BenchmarkGroup<'_, WallTime>, fixtures: &[Fixture]) {
    for fixture in fixtures {
        support::tune(group, fixture.size);
        group.throughput(Throughput::Bytes(fixture.json.len() as u64));
        let doc = B::parse(fixture.json.clone().into_bytes());
        group.bench_with_input(BenchmarkId::new(B::NAME, fixture.id()), &doc, |b, doc| {
            b.iter(|| black_box(B::serialize(black_box(doc))));
        });
    }
}

fn benches(c: &mut Criterion) {
    let fixtures = fixtures::matrix();

    let mut group = c.benchmark_group("b1_split/parse_only");
    register_parse::<SerdeJson>(&mut group, &fixtures);
    register_parse::<SerdeJsonBytes>(&mut group, &fixtures);
    register_parse::<SonicRs>(&mut group, &fixtures);
    register_parse::<SimdJson>(&mut group, &fixtures);
    register_parse::<ApolloJson>(&mut group, &fixtures);
    group.finish();

    let mut group = c.benchmark_group("b1_split/serialize_only");
    register_serialize::<SerdeJson>(&mut group, &fixtures);
    register_serialize::<SerdeJsonBytes>(&mut group, &fixtures);
    register_serialize::<SonicRs>(&mut group, &fixtures);
    register_serialize::<SimdJson>(&mut group, &fixtures);
    register_serialize::<ApolloJson>(&mut group, &fixtures);
    group.finish();
}

criterion_group!(b1_split, benches);
criterion_main!(b1_split);
