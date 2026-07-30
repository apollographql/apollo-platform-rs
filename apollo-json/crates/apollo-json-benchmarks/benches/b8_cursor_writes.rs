//! B8 — cursor writes vs root-path writes (apollo-json only): five field
//! writes into one entity of a shared parsed document, either as five
//! set_path calls that each re-descend from the root, or through one
//! ValueMut cursor that localizes the copy-on-write spine once and then
//! writes locally.

mod support;

use std::hint::black_box;

use apollo_json::{Document, PathSegment};
use apollo_json_benchmarks::baselines::{ApolloJson, Baseline};
use apollo_json_benchmarks::fixtures::{self, Shape, Size};
use criterion::{BatchSize, BenchmarkId, Criterion, criterion_group, criterion_main};

const FIELDS: [&str; 5] = ["sku", "name", "price", "inStock", "id"];

fn benches(c: &mut Criterion) {
    let mut group = c.benchmark_group("b8_cursor_writes");
    for size in [Size::Mb1, Size::Mb10] {
        support::tune(&mut group, size);
        let json = fixtures::generate(Shape::EntityHeavy, size);
        let doc = ApolloJson::parse(json.into_bytes());

        group.bench_with_input(
            BenchmarkId::new(
                "set_path",
                format!("apollo_json/entity_heavy/{}", size.label()),
            ),
            &doc,
            |b, doc| {
                b.iter_batched(
                    || doc.clone(),
                    |doc: Document| {
                        let mut builder = doc.edit();
                        for field in FIELDS {
                            builder
                                .set_path(
                                    &[
                                        PathSegment::Key("data"),
                                        PathSegment::Key("_entities"),
                                        PathSegment::Index(0),
                                        PathSegment::Key(field),
                                    ],
                                    "b8-written",
                                )
                                .expect("path resolves");
                        }
                        black_box(builder.seal())
                    },
                    BatchSize::SmallInput,
                );
            },
        );

        group.bench_with_input(
            BenchmarkId::new(
                "cursor",
                format!("apollo_json/entity_heavy/{}", size.label()),
            ),
            &doc,
            |b, doc| {
                b.iter_batched(
                    || doc.clone(),
                    |doc: Document| {
                        let mut builder = doc.edit();
                        let mut entity = builder
                            .get_mut("data")
                            .and_then(|data| data.get_mut("_entities"))
                            .and_then(|entities| entities.get_mut(0usize))
                            .expect("path resolves");
                        for field in FIELDS {
                            entity.set(field, "b8-written").expect("field applies");
                        }
                        black_box(builder.seal())
                    },
                    BatchSize::SmallInput,
                );
            },
        );
    }
    group.finish();
}

criterion_group!(b8, benches);
criterion_main!(b8);
