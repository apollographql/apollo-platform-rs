//! Execution-style merge of N entity responses into one document
//! (structural sharing, in place once the accumulator is uniquely owned).
//!
//! Chunks are parsed in the setup phase; the measured routine is the fold
//! that deep-merges them into the first chunk.

mod support;

use std::hint::black_box;

use apollo_json_benchmarks::baselines::{
    ApolloJson, Baseline, SerdeJson, SerdeJsonBytes, SimdJson, SonicRs,
};
use apollo_json_benchmarks::fixtures::{self, MergeVariant, Size};
use criterion::measurement::WallTime;
use criterion::{
    BatchSize, BenchmarkGroup, BenchmarkId, Criterion, Throughput, criterion_group, criterion_main,
};

fn register<B: Baseline>(group: &mut BenchmarkGroup<'_, WallTime>, size: Size, chunks: &[String]) {
    support::tune(group, size);
    let total: usize = chunks.iter().map(String::len).sum();
    group.throughput(Throughput::Bytes(total as u64));
    let docs: Vec<B::Doc> = chunks
        .iter()
        .map(|chunk| B::parse(chunk.clone().into_bytes()))
        .collect();
    group.bench_with_input(BenchmarkId::new(B::NAME, size.label()), &docs, |b, docs| {
        b.iter_batched(
            || docs.clone(),
            |docs| black_box(B::merge(docs)),
            BatchSize::LargeInput,
        );
    });
}

fn benches(c: &mut Criterion) {
    for variant in MergeVariant::ALL {
        let mut group = c.benchmark_group(format!("b2_merge/{}", variant.label()));
        for size in Size::ALL {
            let chunks = fixtures::merge_chunks(variant, size);
            register::<SerdeJson>(&mut group, size, &chunks);
            register::<SerdeJsonBytes>(&mut group, size, &chunks);
            register::<SonicRs>(&mut group, size, &chunks);
            register::<SimdJson>(&mut group, size, &chunks);
            register::<ApolloJson>(&mut group, size, &chunks);
        }
        group.finish();
    }
}

criterion_group!(b2, benches);
criterion_main!(b2);
