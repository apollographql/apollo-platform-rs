# apollo-json-benchmarks

Benchmark harness, fixture matrix, and differential corpus for the apollo-json
benchmark gate defined in
[`docs/apollo-json-requirements.md`](../../../docs/apollo-json-requirements.md).
The harness measures five stacks:

- `apollo-json` — the crate under evaluation (arena documents, structural
  sharing, verbatim pass-through serialization). The parser is pure Rust with
  NEON string scanning on aarch64 and a portable fallback elsewhere.
- `serde_json` — the reference owned-DOM stack. Runs without
  `preserve_order` (workspace feature unification would flip
  `serde_json::Map` for every crate in the repo), so keys serialize
  alphabetically; a speed and memory baseline that cannot meet the
  byte-identical bar as-is.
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
| `b9_typed_deserialize` | typed serde deserialization of entity responses into a derive struct with one raw `reviews` field — plain `serde_json`, `serde_json_bytes`, and apollo-json's streaming (`from_slice`) and buffered (`from_slice_with_buffers`) paths, entity-heavy across all sizes |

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

Criterion measures time only. `memory_report` measures heap via a counting
global allocator: peak, resident, and allocation count for every parse across
the fixture matrix, plus operation tables for isolated mutation on a shared
document, the `b2_merge` composition, and the `b6_cache_compose` request.
Peak-vs-resident exposes allocator growth policy — worst-case pre-allocation
and chunk doubling show up as peak far above both resident and input size.
See `MEMORY.md` for a recorded run.

```sh
cargo run -p apollo-json-benchmarks --release --bin memory_report
cargo bench -p apollo-json-benchmarks --bench b5_pinning
```

Both tables are recorded in `MEMORY.md`.

`cargo test --benches` (part of `just ci`) executes each benchmark once in
Criterion's test mode without measuring, so CI stays fast.

## Profiling

`profile_scenarios` runs one hot routine in a tight loop so a sampling
profiler attributes self time cleanly. Build with the workspace `profiling`
profile (release + debug symbols) and record with
[samply](https://github.com/mstange/samply):

```sh
cargo build --profile profiling -p apollo-json-benchmarks --bin profile_scenarios
samply record -- target/profiling/profile_scenarios parse_entity 4000
```

Scenarios: `parse_entity`, `parse_strings`, `serialize_entity`,
`serialize_strings`, `merge`, `compose`; the second argument is the
iteration count (aim for a few seconds of runtime). `samply record` opens
the Firefox Profiler UI; add `--save-only -o profile.json.gz` to keep the
profile instead.

Headline attribution from a recorded run (2026-07-30, Apple M3 Max, top
self-time functions):

- **parse, entity_heavy/1MB** — the parser loop 58% (dispatch, whitespace
  and number scanning, duplicate-key checks, all inlined), string scanning
  24%, `Arena::push_node` 9%, input-copy `memmove` 4%, slab writes 2%,
  up-front UTF-8 validation 0.6%.
- **parse, string_escape_free/1MB** — string scanning 64%, parser loop 12%,
  `memmove` 9%, `push_node` 8%, UTF-8 validation 6%.
- **serialize (both shapes)** — the serializer walk 51–62% and `memmove`
  35–46%: span copying into the pre-sized output buffer is the whole cost.
- **merge (8 chunks + serialize), overlapping_entities/1MB** — arena drop
  18% (releasing per-request foreign references), linear member scans
  (`key_matches_bytes` + `memcmp`) 21%, key/string escaping 11%, the merge
  walk 10%, UTF-8 re-validation of owned text 8%, serializing the result
  15%.
- **cache-compose request, 1MB cache** — serializing the output 24%
  (including `memmove`), arena drop 8%, owned-text re-validation 6%,
  escaping 6%, member scans 10%.

## Recording results

`RESULTS.md`'s results table is regenerated, never hand-edited:

```sh
cargo bench -p apollo-json-benchmarks
cargo run -p apollo-json-benchmarks --bin bench_report
```

Paste the table into `RESULTS.md` below the marker comment under "Full
results", replacing everything after it. The header (host/toolchain of the
recorded run) and the "Headline charts" section above the marker are
maintained by hand — refresh the chart values from the new rows when
re-recording. Criterion's raw estimates stay under `target/criterion/` for
A/B comparison (`--save-baseline`).

`COMPARISON.md` is a separate dated capture: representative pass-through
rows and the memory profile across all five stacks, with the reading of the
numbers. `RESULTS.md` and `MEMORY.md` remain the full-matrix recorded runs.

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

## Correctness gate status

Where each correctness requirement (C1–C8 in the requirements doc) is
implemented and how it runs:

| Gate | Where | How it runs |
|---|---|---|
| C1 parser + structure-aware fuzzing | `apollo-json/fuzz` targets `parse_bytes`, `differential`, `op_sequence` | on demand / CI (below); local smoke runs recorded clean |
| C2 differential corpus | `tests/differential.rs` (this crate) | normal test suite |
| C3 sharing-algebra properties | `apollo-json/tests/properties.rs` (proptest) | normal test suite |
| C4 Miri and ASan/LSan | whole `apollo-json` suite | `cargo +nightly miri test -p apollo-json` is clean; ASan below |
| C5 concurrency | audit + threaded stress in `apollo-json/tests/concurrency.rs` | normal test suite (also under Miri) |
| C6 adversarial inputs | `apollo-json/tests/limits.rs` | normal test suite |
| C7 handle lifecycle | `apollo-json/tests/memory.rs`, `sharing.rs` | normal test suite (allocator-counting parts are native-only) |
| C8 detach/compact fidelity | `apollo-json/tests/memory.rs`, `roundtrip.rs`, `properties.rs` | normal test suite |

The C5 audit conclusion: the crate contains no hand-rolled atomics, locks, or
`unsafe` cross-thread state — every shared lifetime is `std::sync::Arc` and
the only `unsafe` module is the stateless NEON scanner — so there is nothing
for a loom model to check; the threaded stress test covers the interleavings
instead.

Fuzzing (nightly; targets run under ASan by default):

```sh
cd apollo-json/crates/apollo-json
# Seed the byte-level targets from the vendored corpus (optional but useful).
mkdir -p fuzz/corpus/parse_bytes fuzz/corpus/differential
cp ../apollo-json-benchmarks/corpus/JSONTestSuite/test_parsing/*.json fuzz/corpus/parse_bytes/
cp ../apollo-json-benchmarks/corpus/JSONTestSuite/test_parsing/*.json fuzz/corpus/differential/
cargo +nightly fuzz run parse_bytes  -- -max_total_time=600 -max_len=8192
cargo +nightly fuzz run differential -- -max_total_time=600 -max_len=8192
cargo +nightly fuzz run op_sequence  -- -max_total_time=600 -max_len=4096
```

Miri and ASan:

```sh
cargo +nightly miri test -p apollo-json
# ASan; doctests cannot link under sanitizers, hence --tests.
RUSTFLAGS="-Zsanitizer=address" cargo +nightly test -p apollo-json --tests --target aarch64-apple-darwin
```

Still CI-only (not runnable or not meaningful on a local aarch64 macOS
machine):

- **continuous fuzzing** of the three targets with persisted corpora;
- **ASan + LSan on Linux** (`x86_64-unknown-linux-gnu` /
  `aarch64-unknown-linux-gnu`); LeakSanitizer is unsupported on macOS, and
  leaks are otherwise invisible because arenas have no per-node destructors;
- **x86-64 (SSE2) string-scanner parity** — the portable fallback is what
  x86 currently runs — plus recording the benchmark matrix on an x86 host;
- **full five-stack matrix re-record**: `RESULTS.md` and `MEMORY.md` record
  the four-stack run (B9's serde-derive rows are the exception and include
  plain `serde_json`); otherwise the plain `serde_json` column is captured
  for representative rows in `COMPARISON.md` (a full clean re-run takes
  hours on a workstation).
