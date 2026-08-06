//! Cache composition — the driving router workload: a long-lived cache
//! of parsed documents; per request, pull fragments from several cached
//! documents, compose them into a fresh output document, apply a few small
//! field writes, and serialize the output. The cached documents live on
//! across requests and must never observe the composition.
//!
//! The cache holds eight distinct entity-list documents whose combined size
//! is the bench's size label (so `1MB` means eight ~128 KB cached
//! documents). Each measured request pulls fragments spread across the
//! cache — sixteen single entities (`entity_fragments`) or four whole
//! entity lists (`list_fragments`) — writes five fields in the output, and
//! serializes.
//! apollo-json adopts fragments by reference and isolates the writes with
//! copy-on-write; the by-value stacks deep-copy the fragments — their
//! isolation mechanism (sonic-rs clones arena handles and pays its
//! copy-on-write conversion at write time).

mod support;

use std::hint::black_box;

use apollo_json_benchmarks::baselines::{
    ApolloJson, Baseline, PathSeg, SerdeJson, SerdeJsonBytes, SimdJson, SonicRs,
};
use apollo_json_benchmarks::compose;
use apollo_json_benchmarks::fixtures::Size;
use criterion::measurement::WallTime;
use criterion::{
    BenchmarkGroup, BenchmarkId, Criterion, Throughput, criterion_group, criterion_main,
};

struct Scenario {
    size: Size,
    cached_json: Vec<String>,
    fragments: Vec<(usize, Vec<PathSeg>)>,
    writes: Vec<Vec<PathSeg>>,
}

fn register<B: Baseline>(group: &mut BenchmarkGroup<'_, WallTime>, scenario: &Scenario) {
    support::tune(group, scenario.size);
    let cached: Vec<B::Doc> = scenario
        .cached_json
        .iter()
        .map(|json| B::parse(json.clone().into_bytes()))
        .collect();
    // Throughput in output bytes per request.
    let output_len = {
        let output = B::compose(&cached, &scenario.fragments);
        B::serialize(&output).len()
    };
    group.throughput(Throughput::Bytes(output_len as u64));
    group.bench_with_input(
        BenchmarkId::new(B::NAME, format!("entity_cache/{}", scenario.size.label())),
        &cached,
        |b, cached| {
            b.iter(|| {
                let mut output = B::compose(cached, &scenario.fragments);
                for path in &scenario.writes {
                    B::write_field(&mut output, path, "b6-request-write");
                }
                black_box(B::serialize(&output))
            });
        },
    );
}

fn benches(c: &mut Criterion) {
    for granularity in compose::Fragments::ALL {
        let mut group = c.benchmark_group(format!("b6_cache_compose/{}", granularity.label()));
        for size in [Size::Mb1, Size::Mb10] {
            let cached_json = compose::cached_documents(size);
            let scenario = Scenario {
                size,
                fragments: compose::fragments(&cached_json, granularity),
                writes: compose::write_paths(granularity),
                cached_json,
            };
            register::<SerdeJson>(&mut group, &scenario);
            register::<SerdeJsonBytes>(&mut group, &scenario);
            register::<SonicRs>(&mut group, &scenario);
            register::<SimdJson>(&mut group, &scenario);
            register::<ApolloJson>(&mut group, &scenario);
        }
        group.finish();
    }
}

criterion_group!(b6, benches);
criterion_main!(b6);
