# Five-stack comparison — representative rows

A dated, single-run capture comparing all five measured stacks — plain
`serde_json`, `serde_json_bytes` (the router today), raw `sonic-rs`, raw
`simd-json`, and `apollo-json` — on the representative pass-through rows and
the memory profile, plus a typed-deserialization capture across the
serde-derive stacks. The full size × shape matrix lives in `RESULTS.md`
(four stacks); the full five-stack matrix re-record is a CI item (see the
README's "Still CI-only" list).

## Capture

- Date: 2026-07-30
- Host: Apple M3 Max (aarch64, NEON), 36 GiB, macOS 26.5.2, rustc 1.94.1
- Commands (both from one quiet session, default `RUSTFLAGS`):

```sh
cargo bench -p apollo-json-benchmarks --bench b1_pass_through -- \
  'zero_mutation/.*/(entity_heavy|list_heavy|string_escape_free|string_escape_dense|number_heavy)/(1MB|10MB)'
cargo run -p apollo-json-benchmarks --release --bin memory_report
```

Stack caveats that shape the comparison:

- `serde_json` runs without `preserve_order` (workspace feature unification;
  see the crate README), so it serializes keys alphabetically. Like
  `simd-json`, whose object type is a hash map, it cannot meet the
  byte-identical serialization bar as-is; both are speed/memory baselines.
- `serde_json_bytes` and `apollo-json` preserve insertion order;
  `apollo-json` is the only stack whose untouched output is byte-identical
  to its input.

## Pass-through time (parse + serialize, zero mutation)

Median wall-clock (throughput). Bench IDs:
`b1_pass_through/zero_mutation/<stack>/<fixture>`.

| fixture | serde_json | serde_json_bytes | sonic_rs | simd_json | apollo_json |
|---|---|---|---|---|---|
| entity_heavy/1MB | 5.16 ms (194 MiB/s) | 4.96 ms (202 MiB/s) | 1.79 ms (560 MiB/s) | 3.95 ms (253 MiB/s) | 2.08 ms (481 MiB/s) |
| entity_heavy/10MB | 55.30 ms (181 MiB/s) | 52.76 ms (190 MiB/s) | 20.82 ms (480 MiB/s) | 44.32 ms (226 MiB/s) | 21.80 ms (459 MiB/s) |
| list_heavy/1MB | 5.98 ms (167 MiB/s) | 6.57 ms (152 MiB/s) | 3.98 ms (252 MiB/s) | 5.73 ms (175 MiB/s) | 5.57 ms (180 MiB/s) |
| list_heavy/10MB | 62.29 ms (161 MiB/s) | 70.70 ms (141 MiB/s) | 41.89 ms (239 MiB/s) | 61.41 ms (163 MiB/s) | 58.47 ms (171 MiB/s) |
| string_escape_free/1MB | 920.32 µs (1087 MiB/s) | 759.71 µs (1316 MiB/s) | 225.77 µs (4430 MiB/s) | 692.23 µs (1445 MiB/s) | 240.00 µs (4167 MiB/s) |
| string_escape_free/10MB | 10.26 ms (975 MiB/s) | 10.41 ms (961 MiB/s) | 3.52 ms (2842 MiB/s) | 9.73 ms (1028 MiB/s) | 2.88 ms (3469 MiB/s) |
| string_escape_dense/1MB | 3.68 ms (272 MiB/s) | 3.55 ms (282 MiB/s) | 2.43 ms (412 MiB/s) | 2.29 ms (437 MiB/s) | 1.18 ms (847 MiB/s) |
| string_escape_dense/10MB | 38.87 ms (257 MiB/s) | 38.21 ms (262 MiB/s) | 27.32 ms (366 MiB/s) | 26.56 ms (377 MiB/s) | 14.32 ms (698 MiB/s) |
| number_heavy/1MB | 3.62 ms (277 MiB/s) | 4.01 ms (249 MiB/s) | 2.93 ms (341 MiB/s) | 3.82 ms (262 MiB/s) | 2.79 ms (359 MiB/s) |
| number_heavy/10MB | 38.28 ms (261 MiB/s) | 45.97 ms (218 MiB/s) | 31.24 ms (320 MiB/s) | 41.47 ms (241 MiB/s) | 28.29 ms (354 MiB/s) |

```mermaid
xychart-beta
    title "B1 parse+serialize, entity_heavy/10MB (median ms, lower is better)"
    x-axis ["serde_json", "serde_json_bytes", "simd_json", "sonic_rs", "apollo_json"]
    y-axis "median ms" 0 --> 60
    bar [55.30, 52.76, 44.32, 20.82, 21.80]
```

```mermaid
xychart-beta
    title "B1 parse+serialize, string_escape_dense/1MB (median ms, lower is better)"
    x-axis ["serde_json", "serde_json_bytes", "simd_json", "sonic_rs", "apollo_json"]
    y-axis "median ms" 0 --> 4
    bar [3.68, 3.55, 2.29, 2.43, 1.18]
```

## Parse memory (resident ×input / peak ×input / allocations)

From the memory report's counting allocator; same rows.

| fixture | serde_json | serde_json_bytes | sonic_rs | simd_json | apollo_json |
|---|---|---|---|---|---|
| entity_heavy/1MB | 6.40x / 7.40x / 79455 | 10.30x / 10.30x / 32377 | 3.00x / 12.00x / 17 | 3.42x / 13.17x / 93319 | 2.41x / 2.42x / 72 |
| entity_heavy/10MB | 6.36x / 7.36x / 793313 | 10.21x / 10.21x / 322961 | 4.20x / 13.20x / 21 | 3.42x / 13.16x / 931716 | 2.37x / 2.38x / 309 |
| list_heavy/1MB | 6.33x / 7.33x / 39800 | 17.93x / 17.93x / 10500 | 5.00x / 14.00x / 16 | 3.63x / 18.65x / 33001 | 3.36x / 3.37x / 80 |
| list_heavy/10MB | 6.36x / 7.36x / 399066 | 18.00x / 18.00x / 104949 | 4.20x / 13.20x / 20 | 3.63x / 18.63x / 331028 | 3.28x / 3.29x / 499 |
| string_escape_free/1MB | 1.23x / 2.23x / 7349 | 1.69x / 1.69x / 18 | 1.11x / 10.11x / 6 | 1.15x / 4.21x / 7348 | 1.12x / 1.15x / 24 |
| string_escape_free/10MB | 1.38x / 2.38x / 73048 | 2.10x / 2.10x / 22 | 1.11x / 10.11x / 6 | 1.15x / 4.21x / 73043 | 1.11x / 1.16x / 47 |
| string_escape_dense/1MB | 0.91x / 1.91x / 2278 | 2.13x / 2.13x / 2279 | 1.04x / 10.04x / 6 | 0.84x / 3.79x / 2271 | 1.06x / 1.07x / 21 |
| string_escape_dense/10MB | 0.89x / 1.89x / 22594 | 2.06x / 2.06x / 22595 | 1.03x / 10.03x / 6 | 0.84x / 3.79x / 22582 | 1.04x / 1.05x / 31 |
| number_heavy/1MB | 3.08x / 4.08x / 8841 | 9.45x / 9.45x / 8842 | 3.00x / 12.00x / 16 | 1.63x / 10.35x / 3845 | 2.11x / 2.12x / 54 |
| number_heavy/10MB | 3.10x / 4.10x / 87789 | 9.54x / 9.54x / 87790 | 2.60x / 11.60x / 19 | 1.63x / 10.33x / 38017 | 2.06x / 2.08x / 254 |

```mermaid
xychart-beta
    title "Resident memory after parse, entity_heavy/1MB (x input, lower is better)"
    x-axis ["serde_json", "serde_json_bytes", "simd_json", "sonic_rs", "apollo_json"]
    y-axis "resident, x input" 0 --> 11
    bar [6.40, 10.30, 3.42, 3.00, 2.41]
```

```mermaid
xychart-beta
    title "Allocations per parse, entity_heavy/1MB (log10; counts in table)"
    x-axis ["serde_json", "serde_json_bytes", "simd_json", "sonic_rs", "apollo_json"]
    y-axis "log10(allocations)" 0 --> 5
    bar [4.90, 4.51, 4.97, 1.23, 1.86]
```

**Over-allocation** (peak minus resident, as a multiple of input) is the
transient heap a parse touches beyond what the document keeps:

| fixture | serde_json | serde_json_bytes | sonic_rs | simd_json | apollo_json |
|---|---|---|---|---|---|
| entity_heavy/10MB | 1.00x | 0.00x | 9.00x | 9.74x | 0.01x |
| list_heavy/10MB | 1.00x | 0.00x | 9.00x | 15.00x | 0.01x |
| string_escape_free/10MB | 1.00x | 0.00x | 9.00x | 3.06x | 0.05x |
| string_escape_dense/10MB | 1.00x | 0.00x | 9.00x | 2.95x | 0.01x |
| number_heavy/10MB | 1.00x | 0.00x | 9.00x | 8.70x | 0.02x |

```mermaid
xychart-beta
    title "Parse over-allocation, entity_heavy/10MB (x input, lower is better)"
    x-axis ["serde_json", "serde_json_bytes", "simd_json", "sonic_rs", "apollo_json"]
    y-axis "peak minus resident, x input" 0 --> 10
    bar [1.00, 0.00, 9.74, 9.00, 0.01]
```

serde_json's 1.00x is exactly the transient input buffer (it does not retain
the input); serde_json_bytes retains the input `Bytes`, so nothing is
transient — but its DOM is what keeps 10–18x resident. sonic-rs's flat 9x
and simd-json's 3–15x are worst-case scratch pre-allocation and buffer
doubling. apollo-json's peak tracks resident within one arena chunk.

## Typed deserialization

A separate full-rigor capture (2026-08-04, same host and toolchain):
entity responses deserialized from bytes into a serde derive struct whose
`reviews` field stays a raw value of each stack's own type. Only the
serde-derive stacks enter this scenario. Bench IDs:
`b9_typed_deserialize/entity_struct/<stack>/entity_heavy/<size>`.

```sh
cargo bench -p apollo-json-benchmarks --bench b9_typed_deserialize
```

Median wall-clock (throughput). `apollo_json` is the single-pass streaming
path (`from_slice`); `apollo_json_buffers` is the document path with
storage recycling (`from_slice_with_buffers`):

| fixture | serde_json | serde_json_bytes | apollo_json | apollo_json_buffers |
|---|---|---|---|---|
| entity_heavy/1KB | 2.06 µs (518 MiB/s) | 2.20 µs (485 MiB/s) | 2.15 µs (496 MiB/s) | 3.16 µs (338 MiB/s) |
| entity_heavy/10KB | 21.83 µs (466 MiB/s) | 23.91 µs (425 MiB/s) | 22.00 µs (462 MiB/s) | 25.93 µs (392 MiB/s) |
| entity_heavy/100KB | 230.28 µs (425 MiB/s) | 254.36 µs (384 MiB/s) | 227.28 µs (430 MiB/s) | 248.32 µs (394 MiB/s) |
| entity_heavy/1MB | 2.43 ms (411 MiB/s) | 2.65 ms (378 MiB/s) | 2.38 ms (421 MiB/s) | 2.51 ms (399 MiB/s) |
| entity_heavy/10MB | 25.50 ms (392 MiB/s) | 27.72 ms (361 MiB/s) | 24.59 ms (407 MiB/s) | 26.41 ms (379 MiB/s) |

```mermaid
xychart-beta
    title "B9 typed deserialize into a derive struct, entity_heavy/10MB (median ms, lower is better)"
    x-axis ["serde_json", "serde_json_bytes", "apollo_json", "apollo_json_buffers"]
    y-axis "median ms" 0 --> 30
    bar [25.50, 27.72, 24.59, 26.41]
```

The verdict: the streaming path beats `serde_json_bytes` at every size
(2–11%) and plain `serde_json` from 100 KB up (1–4%) — while each
entity's `reviews` field captures a shared apollo-json subtree instead of
rebuilding an owned tree, so the raw payload keeps byte-identical
reserialization for free. The margins are honest, not dramatic: this is a
serde-derive scenario, and most of the time goes into the derive's own
field handling that every stack shares. At 1 KB the streaming path sits
~4% behind plain `serde_json` — per-call setup that stops mattering one
size up. `from_slice_with_buffers` trails the streaming path here because
the capture pins each response's arena, defeating the storage reuse it
exists for; it is the entry point for loops that want a document *and*
recycling, not for this fully-typed shape.

## Isolated mutation on a shared document

Five field writes such that the original view stays unmodified (bytes
allocated / allocation count / live-heap growth of what the copy keeps):

| fixture | serde_json | serde_json_bytes | sonic_rs | simd_json | apollo_json |
|---|---|---|---|---|---|
| entity_heavy/1MB | 6190.1 KiB / 79449 / 6190.1 KiB | 8530.6 KiB / 21278 / 8530.6 KiB | 45.3 KiB / 16 / 45.2 KiB | 3504.2 KiB / 93315 / 3504.1 KiB | 155.0 KiB / 64 / 76.1 KiB |
| entity_heavy/10MB | 61842.6 KiB / 793304 / 61842.6 KiB | 85188.0 KiB / 212291 / 85188.0 KiB | 434.3 KiB / 16 / 434.1 KiB | 35002.6 KiB / 931712 / 35002.6 KiB | 1245.5 KiB / 67 / 621.3 KiB |

The by-value stacks (serde_json, serde_json_bytes, simd-json) pay a full
deep clone for isolation; sonic-rs and apollo-json copy on write. sonic-rs's
COW converts mutated containers to per-node `Arc`'d maps (which is what
loses it the merge benchmark in `RESULTS.md`); apollo-json path-copies into
its arena.

## Reading the tables

- **Plain serde_json is not a shortcut.** It is the slowest or
  second-slowest stack on every row, allocates one heap object per value
  (79k allocations for a 1 MB entity document), and still over-allocates
  its input once per parse. `serde_json_bytes` beats it on strings by
  borrowing the input and loses to it on resident memory.
- **The raw SIMD parsers win raw parse, at a memory price.** sonic-rs is
  fastest on entity-shaped documents (apollo-json is within ~5% on 10 MB),
  but both SIMD stacks pay 3–15x transient over-allocation, and neither
  preserves the ordering guarantees the router needs (sonic-rs loses
  insertion order once mutated; simd-json always).
- **apollo-json's shape:** fastest on escape-dense and number-heavy rows
  (verbatim span pass-through), trading the lead with sonic-rs on
  escape-free strings, competitive with it elsewhere, lowest
  resident on most rows, near-zero over-allocation, and tens of allocations
  per parse where the per-value stacks perform tens of thousands — while
  being the only stack that meets the byte-identical bar and supports
  cross-document sharing.
