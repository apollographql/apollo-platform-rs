//! Typed deserialization — entity responses into a derive struct with one
//! raw pass-through field.
//!
//! Each stack deserializes the entity-heavy fixture from bytes into the
//! same `Response` shape; the `reviews` field stays a raw value of the
//! stack's own type. apollo-json's streaming path delimits each `reviews`
//! subtree and parses just those bytes into a per-capture arena;
//! `serde_json::Value` and `serde_json_bytes::Value` rebuild owned trees.

mod support;

use std::hint::black_box;

use apollo_json_benchmarks::fixtures::{self, Shape, Size};
use criterion::measurement::WallTime;
use criterion::{
    BenchmarkGroup, BenchmarkId, Criterion, Throughput, criterion_group, criterion_main,
};
use serde::Deserialize;
use serde::de::DeserializeOwned;

#[derive(Deserialize)]
struct Response<V> {
    data: Data<V>,
}

#[derive(Deserialize)]
struct Data<V> {
    #[serde(rename = "_entities")]
    entities: Vec<Entity<V>>,
}

/// The federation entity from the fixture, fully typed except for the
/// `reviews` payload, which each stack keeps in its own raw-value type.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entity<V> {
    #[serde(rename = "__typename")]
    typename: String,
    id: String,
    sku: String,
    name: String,
    description: String,
    price: f64,
    quantity_available: u32,
    in_stock: bool,
    tags: Vec<String>,
    dimensions: Dimensions,
    reviews: V,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Dimensions {
    weight_kg: f64,
    height_cm: u32,
    width_cm: u32,
}

/// Reads every typed field, proving the derive actually populated them.
fn checksum<V>(entity: &Entity<V>) -> usize {
    entity.typename.len()
        + entity.id.len()
        + entity.sku.len()
        + entity.name.len()
        + entity.description.len()
        + entity.price as usize
        + entity.quantity_available as usize
        + usize::from(entity.in_stock)
        + entity.tags.len()
        + entity.dimensions.weight_kg as usize
        + entity.dimensions.height_cm as usize
        + entity.dimensions.width_cm as usize
        + std::mem::size_of_val(&entity.reviews)
}

fn register<V: DeserializeOwned>(
    group: &mut BenchmarkGroup<'_, WallTime>,
    name: &str,
    id: &str,
    size: Size,
    input: &[u8],
    deserialize: fn(&[u8]) -> Response<V>,
) {
    support::tune(group, size);
    group.throughput(Throughput::Bytes(input.len() as u64));
    // Smoke check outside the timed loop: the fixture matches the struct.
    let response = deserialize(input);
    assert!(!response.data.entities.is_empty());
    assert!(response.data.entities.iter().map(checksum).sum::<usize>() > 0);
    group.bench_with_input(BenchmarkId::new(name, id), &input, |b, input| {
        b.iter(|| black_box(deserialize(input)));
    });
}

/// The apollo-json recycling entry point. The `reviews` capture keeps each
/// response's arena alive past the call, so the arena itself cannot be
/// reclaimed — this row measures what buffer reuse still buys under capture.
fn register_buffered(group: &mut BenchmarkGroup<'_, WallTime>, id: &str, size: Size, input: &[u8]) {
    support::tune(group, size);
    group.throughput(Throughput::Bytes(input.len() as u64));
    let options = apollo_json::ParseOptions::default();
    let mut buffers = apollo_json::ParseBuffers::new();
    let deserialize = move |input: &[u8],
                            buffers: &mut apollo_json::ParseBuffers|
          -> Response<apollo_json::Value> {
        apollo_json::from_slice_with_buffers(input, &options, buffers)
            .expect("fixture deserializes")
    };
    let response = deserialize(input, &mut buffers);
    assert!(!response.data.entities.is_empty());
    assert!(response.data.entities.iter().map(checksum).sum::<usize>() > 0);
    group.bench_with_input(
        BenchmarkId::new("apollo_json_buffers", id),
        &input,
        |b, input| {
            b.iter(|| black_box(deserialize(input, &mut buffers)));
        },
    );
}

fn benches(c: &mut Criterion) {
    let mut group = c.benchmark_group("b9_typed_deserialize/entity_struct");
    for size in Size::ALL {
        let fixture = fixtures::generate(Shape::EntityHeavy, size);
        let id = format!("entity_heavy/{}", size.label());
        let input = fixture.as_bytes();
        register::<serde_json::Value>(&mut group, "serde_json", &id, size, input, |input| {
            serde_json::from_slice(input).expect("fixture deserializes")
        });
        register::<serde_json_bytes::Value>(
            &mut group,
            "serde_json_bytes",
            &id,
            size,
            input,
            |input| serde_json::from_slice(input).expect("fixture deserializes"),
        );
        register::<apollo_json::Value>(&mut group, "apollo_json", &id, size, input, |input| {
            apollo_json::from_slice(input).expect("fixture deserializes")
        });
        register_buffered(&mut group, &id, size, input);
    }
    group.finish();
}

criterion_group!(b9, benches);
criterion_main!(b9);
