# apollo-json-benchmarks

Benchmark harness, fixture matrix, and differential corpus for the apollo-json
benchmark gate (B1–B5) defined in
[`docs/apollo-json-requirements.md`](../../../docs/apollo-json-requirements.md).
The harness measures four stacks:

- `apollo-json` — the crate under evaluation (arena documents, structural
  sharing, verbatim pass-through serialization). The current parser is pure
  Rust without SIMD, so its raw parse throughput trails the SIMD stacks.
- `serde_json_bytes` — the router's JSON stack today. Parses with
  `Value::from_bytes` (string leaves borrow the input `Bytes`), `preserve_order`
  enabled, matching router usage.
- `sonic-rs` — raw SIMD parser/serializer with an arena/tape document model.
- `simd-json` — raw SIMD parser (owned DOM). Its object type is a hash map, so
  serialized key order is not insertion order; it can never meet the
  byte-identical bar (R10) as-is, but is a valid speed baseline.

## Benchmarks

| Target | Measures |
|---|---|
| `b1_pass_through` | parse + serialize, `zero_mutation` and `sparse_mutation` variants, full size × shape matrix |
| `b2_merge` | fold-merge of 8 subgraph-response chunks, `overlapping_entities` / `disjoint_siblings` / `repeated_subtree` variants |
| `b3_sparse_access` | plugin-style read + modify of the first five scalar leaves on a shared parsed document (the COW cost model) |
| `b4_convert` | conversion to/from `serde_json_bytes::Value` (`to_legacy` / `from_legacy`) |
| `b5_pinning` | resident amplification after retaining 1% of an entity-heavy parse, with and without `detach()` (memory report, not a timing benchmark; see `MEMORY.md`) |
| `b6_cache_compose` | one cache-composition request: fragments pulled from a long-lived cache of parsed documents, composed into a fresh output, five field writes, serialize — `entity_fragments` and `list_fragments` granularities; the memory side is in `MEMORY.md` |
| `b7_serialize_forms` | apollo-json serialization forms on a parsed document: `to_vec`, `to_bytes`, `write_to`, and 16 KiB chunk streaming (no baseline equivalents) |
| `b8_cursor_writes` | apollo-json cursor writes vs root-path writes: five field writes into one entity of a shared document |

Bench IDs follow `<benchmark>/<variant>/<baseline>/<shape>/<size>`.

```sh
# Everything (~45 minutes across the four stacks; see RESULTS.md for a recorded run)
cargo bench -p apollo-json-benchmarks

# One benchmark, filtered — the positional argument is a regex over bench IDs
cargo bench -p apollo-json-benchmarks --bench b1_pass_through -- 'entity_heavy/100KB$'
cargo bench -p apollo-json-benchmarks --bench b2_merge -- overlapping

# Iterating on a change? Filter to representative cells and use quick
# sampling — seconds instead of minutes. Full-rigor runs are only needed
# when re-recording RESULTS.md.
cargo bench -p apollo-json-benchmarks --bench b1_split -- --quick 'apollo_json/(entity_heavy|list_heavy)/1MB'
```

On x86-64 runners set `RUSTFLAGS="-C target-cpu=native"` so sonic-rs and
simd-json use the full SIMD width; on aarch64 (NEON) no flag is needed.

## Memory testing

Criterion measures time only. `memory_report` measures heap via a counting global allocator: peak,
resident, and allocation count for every parse across the fixture matrix,
plus operation tables for isolated mutation on a shared document, the B2
merge composition, and the B6 cache-composition request. Peak-vs-resident exposes allocator
growth policy — worst-case pre-allocation and chunk doubling show up as peak
far above both resident and input size. See `MEMORY.md` for a recorded run.

```sh
cargo run -p apollo-json-benchmarks --release --bin memory_report
cargo bench -p apollo-json-benchmarks --bench b5_pinning
```

Both tables are recorded in `MEMORY.md`.

`cargo test --benches` (part of `just ci`) executes each benchmark once in
Criterion's test mode without measuring, so CI stays fast.

## Recording results

`RESULTS.md` is regenerated, never hand-edited:

```sh
cargo bench -p apollo-json-benchmarks
cargo run -p apollo-json-benchmarks --bin bench_report
```

Paste the table into `RESULTS.md` together with the host/toolchain header
describing the machine the run was captured on. Criterion's raw estimates stay
under `target/criterion/` for A/B comparison (`--save-baseline`).

## Fixture matrix

`src/fixtures` generates the size × shape matrix from the requirements doc:
sizes ~1 KB / ~10 KB / ~100 KB / ~1 MB / ~10 MB; shapes entity-heavy,
list-heavy, deeply-nested, wide-object, string-heavy (escape-free and
escape-dense), and number-heavy. Merge scenarios (B2) add
overlapping-entities, disjoint-siblings, and repeated-subtree (high sharing
factor) chunk sets. Generation is seeded per cell — fixtures are
byte-identical across runs and machines.

All fixtures are **synthetic**. The entity-heavy documents imitate federation
`_entities` response shapes; they are not captures of production traffic.
Assumptions baked into the generator:

- **Nesting depth 119** for the deeply-nested shape, sitting just under
  apollo-json's default depth cap of 128 (also serde_json's default recursion
  limit, which `serde_json_bytes` inherits).
- **10 MB is "near the arena cap"** per the requirements doc's size ladder; no
  concrete cap is defined yet.
- **Wide objects hold ~400 keys** from 10 KB upward; at 1 KB the width is
  reduced to fit the size budget.

Write the matrix to disk (for the differential check or downstream spikes):

```sh
cargo run -p apollo-json-benchmarks --bin generate_fixtures -- out-dir
```

## Differential corpus (shared asset for both gates)

The corpus for the correctness gate's byte-identical serialization check
(C2, seeded by `tests/differential.rs`) is the union of:

- **JSONTestSuite**, vendored under `corpus/JSONTestSuite/` (see its README
  for provenance), exposed through `apollo_json_benchmarks::corpus`; and
- **this fixture matrix**, regenerated deterministically or materialized with
  `generate_fixtures`.

The benchmark and correctness gates deliberately share these documents: the
inputs that produce the performance numbers are the same ones that must
round-trip byte-identically through `serde_json_bytes` and apollo-json.
