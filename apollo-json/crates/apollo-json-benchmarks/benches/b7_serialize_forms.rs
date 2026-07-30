//! B7 — apollo-json serialization forms on an already-parsed document:
//! one contiguous buffer (`to_vec`), a shareable buffer (`to_bytes`), a
//! chunked writer (`write_to` into a pre-allocated sink), and chunk-stream
//! consumption at a 16 KiB target (`chunks_16k`). The interesting question
//! is whether streaming pass-through beats materializing one buffer via
//! zero-copy chunks. apollo-json only — the baselines have no equivalent
//! forms.

mod support;

use std::hint::black_box;

use apollo_json_benchmarks::baselines::{ApolloJson, Baseline};
use apollo_json_benchmarks::fixtures::{self, Shape, Size};
use criterion::measurement::WallTime;
use criterion::{
    BenchmarkGroup, BenchmarkId, Criterion, Throughput, criterion_group, criterion_main,
};

fn register(
    group: &mut BenchmarkGroup<'_, WallTime>,
    variant: &str,
    shape: Shape,
    size: Size,
    routine: impl Fn(&apollo_json::Document) -> usize,
) {
    support::tune(group, size);
    let json = fixtures::generate(shape, size);
    group.throughput(Throughput::Bytes(json.len() as u64));
    let doc = ApolloJson::parse(json.into_bytes());
    group.bench_with_input(
        BenchmarkId::new(
            variant,
            format!("apollo_json/{}/{}", shape.label(), size.label()),
        ),
        &doc,
        |b, doc| b.iter(|| black_box(routine(doc))),
    );
}

fn benches(c: &mut Criterion) {
    let mut group = c.benchmark_group("b7_serialize_forms");
    for shape in [Shape::EntityHeavy, Shape::StringEscapeFree] {
        for size in [Size::Mb1, Size::Mb10] {
            register(&mut group, "to_vec", shape, size, |doc| doc.to_vec().len());
            register(&mut group, "to_bytes", shape, size, |doc| {
                doc.to_bytes().len()
            });
            register(&mut group, "write_to_sink", shape, size, |doc| {
                let mut sink = std::io::sink();
                doc.write_to(&mut sink).expect("sink cannot fail");
                0
            });
            register(&mut group, "chunks_16k", shape, size, |doc| {
                doc.clone()
                    .into_chunks(16 * 1024)
                    .map(|chunk| black_box(chunk).len())
                    .sum()
            });
        }
    }
    group.finish();
}

criterion_group!(b7, benches);
criterion_main!(b7);
