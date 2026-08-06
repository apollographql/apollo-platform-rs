//! Tight-loop driver for sampling profilers (see the README's "Profiling"
//! section for the recipe).
//!
//! Each scenario runs one hot routine repeatedly so a sampling profiler
//! attributes self time to the routine rather than to setup. Fixture
//! generation happens before the loop; the per-iteration input clone is the
//! unavoidable cost of parse consuming its buffer and shows up in profiles
//! as `memcpy`.
//!
//! ```sh
//! cargo build --profile profiling -p apollo-json-benchmarks --bin profile_scenarios
//! samply record --save-only -o /tmp/parse.json.gz -- \
//!     target/profiling/profile_scenarios parse_entity 5000
//! ```

use std::hint::black_box;

use apollo_json_benchmarks::baselines::{ApolloJson, Baseline, PathSeg};
use apollo_json_benchmarks::compose;
use apollo_json_benchmarks::fixtures::{self, MergeVariant, Shape, Size};

fn usage() -> ! {
    eprintln!(
        "usage: profile_scenarios <scenario> [iters]\n\
         scenarios: parse_entity, parse_entity_recycled, parse_strings, \
         serialize_entity, serialize_strings, typed_entity, typed_entity_slice, \
         merge, compose"
    );
    std::process::exit(2);
}

fn main() {
    let mut args = std::env::args().skip(1);
    let scenario = args.next().unwrap_or_else(|| usage());
    let iters: usize = args
        .next()
        .map(|s| s.parse().expect("iters must be a number"))
        .unwrap_or(2000);

    let mut sink = 0usize;
    match scenario.as_str() {
        "parse_entity" => sink = parse_loop(Shape::EntityHeavy, iters),
        "parse_entity_recycled" => {
            let json = fixtures::generate(Shape::EntityHeavy, Size::Mb1).into_bytes();
            let options = apollo_json::ParseOptions::default();
            let mut buffers = apollo_json::ParseBuffers::new();
            for _ in 0..iters {
                let doc = apollo_json::Document::parse_with_buffers(
                    black_box(json.clone()),
                    &options,
                    &mut buffers,
                )
                .expect("fixture parses");
                sink += doc.root().len().unwrap_or(0);
                doc.recycle(&mut buffers);
            }
        }
        "parse_strings" => sink = parse_loop(Shape::StringEscapeFree, iters),
        "typed_entity" => {
            // Isolates the document-walk visitor path: parse once, drive the
            // typed deserializer over the same document every iteration.
            let json = fixtures::generate(Shape::EntityHeavy, Size::Mb1).into_bytes();
            let doc = ApolloJson::parse(json);
            for _ in 0..iters {
                let response: TypedResponse =
                    apollo_json::from_document(black_box(&doc)).expect("fixture deserializes");
                sink += black_box(response).data.entities.len();
            }
        }
        "typed_entity_slice" => {
            // The streaming byte-input path per iteration, the b9
            // benchmark's shape.
            let json = fixtures::generate(Shape::EntityHeavy, Size::Mb1).into_bytes();
            for _ in 0..iters {
                let response: TypedResponse =
                    apollo_json::from_slice(black_box(&json)).expect("fixture deserializes");
                sink += black_box(response).data.entities.len();
            }
        }
        "serialize_entity" => sink = serialize_loop(Shape::EntityHeavy, iters),
        "serialize_strings" => sink = serialize_loop(Shape::StringEscapeFree, iters),
        "merge" => {
            let chunks = fixtures::merge_chunks(MergeVariant::OverlappingEntities, Size::Mb1);
            let docs: Vec<_> = chunks
                .iter()
                .map(|c| ApolloJson::parse(c.clone().into_bytes()))
                .collect();
            for _ in 0..iters {
                sink += ApolloJson::serialize(&black_box(ApolloJson::merge(docs.clone()))).len();
            }
        }
        "compose" => {
            let cached_json = compose::cached_documents(Size::Mb1);
            let fragments = compose::fragments(&cached_json, compose::Fragments::Entities);
            let writes = compose::write_paths(compose::Fragments::Entities);
            let cached: Vec<_> = cached_json
                .iter()
                .map(|json| ApolloJson::parse(json.clone().into_bytes()))
                .collect();
            for _ in 0..iters {
                sink += request(&cached, &fragments, &writes);
            }
        }
        _ => usage(),
    }
    // Keep the results observable so the loops cannot be optimized away.
    println!("{scenario}: {iters} iterations, sink {sink}");
}

/// The b9 benchmark's response shape: fully typed entities with one raw
/// pass-through field captured by reference.
#[derive(serde::Deserialize)]
struct TypedResponse {
    data: TypedData,
}

#[derive(serde::Deserialize)]
struct TypedData {
    #[serde(rename = "_entities")]
    entities: Vec<TypedEntity>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[expect(dead_code, reason = "fields exist to drive the deserializer")]
struct TypedEntity {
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
    dimensions: TypedDimensions,
    reviews: apollo_json::Value,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[expect(dead_code, reason = "fields exist to drive the deserializer")]
struct TypedDimensions {
    weight_kg: f64,
    height_cm: u32,
    width_cm: u32,
}

fn parse_loop(shape: Shape, iters: usize) -> usize {
    let json = fixtures::generate(shape, Size::Mb1).into_bytes();
    let mut sink = 0usize;
    for _ in 0..iters {
        let doc = ApolloJson::parse(black_box(json.clone()));
        sink += black_box(doc).root().len().unwrap_or(0);
    }
    sink
}

fn serialize_loop(shape: Shape, iters: usize) -> usize {
    let json = fixtures::generate(shape, Size::Mb1).into_bytes();
    let doc = ApolloJson::parse(json);
    let mut sink = 0usize;
    for _ in 0..iters {
        sink += black_box(ApolloJson::serialize(black_box(&doc))).len();
    }
    sink
}

/// One cache-composition request: compose, write, serialize.
fn request(
    cached: &[apollo_json::Document],
    fragments: &[(usize, Vec<PathSeg>)],
    writes: &[Vec<PathSeg>],
) -> usize {
    let mut output = ApolloJson::compose(cached, fragments);
    for path in writes {
        ApolloJson::write_field(&mut output, path, "profile-write");
    }
    ApolloJson::serialize(&output).len()
}
