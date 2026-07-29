//! B3 — sparse field access (plugin-style: read then modify a handful of
//! fields on an already-parsed document), the COW cost model that feeds the
//! wasm handle-vs-bulk crossover.
//!
//! The measured routine starts from a clone of the parsed document (the
//! setup retains the original, so the clone is shared): it reads
//! [`FIELD_COUNT`] scalar leaves by precomputed path, then overwrites each
//! with a string. For the by-value stacks the clone is a deep copy paid in
//! setup; for the arena stacks the clone is a refcount bump and the writes
//! pay the copy-on-write path — exactly the plugin scenario.

mod support;

use std::hint::black_box;

use apollo_json_benchmarks::baselines::{
    ApolloJson, Baseline, PathSeg, SerdeJsonBytes, SimdJson, SonicRs,
};
use apollo_json_benchmarks::fixtures::{self, Fixture};
use criterion::measurement::WallTime;
use criterion::{
    BatchSize, BenchmarkGroup, BenchmarkId, Criterion, criterion_group, criterion_main,
};

/// Fields read and modified per iteration (fewer when the document has
/// fewer scalar leaves, e.g. the smallest deeply-nested fixture).
const FIELD_COUNT: usize = 5;

/// Paths of the first [`FIELD_COUNT`] scalar leaves in document order,
/// computed independently of the measured stacks.
fn scalar_leaf_paths(json: &str) -> Vec<Vec<PathSeg>> {
    let root: serde_json::Value = serde_json::from_str(json).expect("fixture parses");
    let mut found = Vec::new();
    let mut stack: Vec<(&serde_json::Value, Vec<PathSeg>)> = vec![(&root, Vec::new())];
    while let Some((value, path)) = stack.pop() {
        if found.len() == FIELD_COUNT {
            break;
        }
        match value {
            serde_json::Value::Object(map) => {
                for (key, child) in map.iter().rev() {
                    let mut path = path.clone();
                    path.push(PathSeg::Key(key.clone()));
                    stack.push((child, path));
                }
            }
            serde_json::Value::Array(items) => {
                for (index, child) in items.iter().enumerate().rev() {
                    let mut path = path.clone();
                    path.push(PathSeg::Index(index));
                    stack.push((child, path));
                }
            }
            _ => found.push(path),
        }
    }
    found
}

fn register<B: Baseline>(
    group: &mut BenchmarkGroup<'_, WallTime>,
    fixture: &Fixture,
    paths: &[Vec<PathSeg>],
) {
    support::tune(group, fixture.size);
    let doc = B::parse(fixture.json.clone().into_bytes());
    group.bench_with_input(BenchmarkId::new(B::NAME, fixture.id()), &doc, |b, doc| {
        b.iter_batched(
            || doc.clone(),
            |mut doc| {
                let mut read_bytes = 0usize;
                for path in paths {
                    read_bytes += B::read_field(&doc, path).len();
                }
                for path in paths {
                    B::write_field(&mut doc, path, "b3-sparse-access-written-value");
                }
                black_box((doc, read_bytes))
            },
            BatchSize::LargeInput,
        );
    });
}

fn benches(c: &mut Criterion) {
    let fixtures = fixtures::matrix();
    let mut group = c.benchmark_group("b3_sparse_access/read_modify");
    for fixture in &fixtures {
        let paths = scalar_leaf_paths(&fixture.json);
        assert!(!paths.is_empty(), "{} has scalar leaves", fixture.id());
        register::<SerdeJsonBytes>(&mut group, fixture, &paths);
        register::<SonicRs>(&mut group, fixture, &paths);
        register::<SimdJson>(&mut group, fixture, &paths);
        register::<ApolloJson>(&mut group, fixture, &paths);
    }
    group.finish();
}

criterion_group!(b3, benches);
criterion_main!(b3);
