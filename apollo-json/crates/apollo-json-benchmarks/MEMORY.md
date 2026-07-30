# Memory profile — recorded run with apollo-json

Regenerated, never hand-edited:

```sh
cargo run -p apollo-json-benchmarks --release --bin memory_report
cargo bench -p apollo-json-benchmarks --bench b5_pinning
```

Host: Apple M3 Max, 36 GiB, macOS 26.5.2, rustc 1.94.1. All values come
from a counting global allocator. The apollo_json merge-composition cells
(and their charts) were refreshed on 2026-07-30 after merge started copying
inserted scalars instead of adopting them by reference; allocator counts
are deterministic, so the rest of the recorded run remains comparable. In the parse profile, resident and peak
are heap deltas relative to input size and allocs is the number of heap
allocations the parse performs (including the input buffer handed to it).
The operation tables report bytes allocated during the operation, the
allocation count, and the live-heap growth of what the operation keeps.

Reading the parse profile: sonic-rs's resident is 1-5x but peak jumps ~9x
above resident from 1 MB up (worst-case scratch pre-allocation plus chunk
doubling), while apollo-json's peak tracks resident within one chunk — the
bounded growth policy — and a parse performs tens to a few hundred
allocations (the arena's fixed-size chunks plus scratch) where the
per-value stacks perform one per container or string.

Reading the operation tables: isolation is what costs the by-value stacks —
mutating five fields of a shared 1 MB document deep-clones it
(serde_json_bytes: ~8.5 MiB and ~21k allocations per isolated mutation)
where apollo-json path-copies (~155 KiB, 64 allocations, and roughly half
of that is one-time 64 KiB chunk grain). In the cache-composition tables,
apollo-json's output resident is the composition skeleton plus its changes
— fragments stay in the cached arenas by reference — so the output pins
those arenas: 100% of the cache at entity granularity (every cached
document contributes), 50% at list granularity (four of eight documents
referenced). That pinning is free here — the cache owns those arenas for
its own lifetime anyway — and `detach()` is only required when an output
must outlive cache eviction. serde_json_bytes shows the same effect in
miniature: its cloned fragments share the input `Bytes`, pinning the
referenced documents' input buffers.

## Parse profile (resident / peak / allocations vs input)

| fixture | input | serde_json_bytes resident / peak / allocs | sonic_rs resident / peak / allocs | simd_json resident / peak / allocs | apollo_json resident / peak / allocs |
|---|---|---|---|---|---|
| entity_heavy/1KB | 1120 | 10.47x / 10.47x / 39 | 4.27x / 5.27x / 6 | 3.47x / 13.30x / 111 | 3.11x / 3.80x / 19 |
| entity_heavy/10KB | 10661 | 10.13x / 10.13x / 331 | 4.03x / 5.03x / 9 | 3.40x / 13.11x / 954 | 2.70x / 2.78x / 27 |
| entity_heavy/100KB | 102529 | 10.42x / 10.42x / 3186 | 3.55x / 4.55x / 12 | 3.43x / 13.20x / 9176 | 3.32x / 3.35x / 41 |
| entity_heavy/1MB | 1048859 | 10.30x / 10.30x / 32377 | 3.00x / 12.00x / 17 | 3.42x / 13.17x / 93319 | 2.41x / 2.42x / 72 |
| entity_heavy/10MB | 10485869 | 10.21x / 10.21x / 322961 | 4.20x / 13.20x / 21 | 3.42x / 13.16x / 931716 | 2.37x / 2.38x / 309 |
| list_heavy/1KB | 1135 | 16.97x / 16.97x / 18 | 3.79x / 4.79x / 5 | 3.67x / 18.48x / 54 | 5.53x / 6.15x / 20 |
| list_heavy/10KB | 10804 | 19.07x / 19.07x / 132 | 3.85x / 4.85x / 7 | 3.65x / 18.71x / 354 | 4.82x / 4.89x / 23 |
| list_heavy/100KB | 102755 | 18.22x / 18.22x / 1055 | 3.53x / 4.53x / 10 | 3.63x / 18.63x / 3274 | 3.56x / 3.58x / 30 |
| list_heavy/1MB | 1048811 | 17.93x / 17.93x / 10500 | 5.00x / 14.00x / 16 | 3.63x / 18.65x / 33001 | 3.36x / 3.37x / 80 |
| list_heavy/10MB | 10486005 | 18.00x / 18.00x / 104949 | 4.20x / 13.20x / 20 | 3.63x / 18.63x / 331028 | 3.28x / 3.29x / 499 |
| deeply_nested/1KB | 963 | 96.24x / 96.24x / 355 | 17.53x / 18.53x / 8 | 16.77x / 42.43x / 599 | 7.10x / 18.65x / 26 |
| deeply_nested/10KB | 10381 | 97.23x / 97.23x / 3838 | 13.58x / 14.58x / 11 | 16.91x / 42.65x / 6399 | 7.98x / 9.07x / 37 |
| deeply_nested/100KB | 102671 | 97.29x / 97.29x / 37945 | 11.21x / 12.21x / 14 | 16.92x / 42.68x / 63239 | 7.55x / 7.67x / 53 |
| deeply_nested/1MB | 1048689 | 97.42x / 97.42x / 387515 | 17.00x / 26.00x / 20 | 16.93x / 42.68x / 645849 | 6.56x / 6.59x / 158 |
| deeply_nested/10MB | 10485795 | 97.35x / 97.35x / 3874652 | 13.80x / 22.80x / 23 | 16.93x / 42.68x / 6457739 | 6.47x / 6.48x / 1100 |
| wide_object/1KB | 1099 | 16.23x / 16.23x / 27 | 6.68x / 7.68x / 5 | 6.40x / 19.28x / 115 | 5.18x / 6.36x / 20 |
| wide_object/10KB | 10846 | 12.54x / 12.54x / 39 | 5.54x / 6.54x / 5 | 5.04x / 18.98x / 972 | 4.86x / 5.63x / 29 |
| wide_object/100KB | 104103 | 12.34x / 12.34x / 314 | 5.88x / 6.88x / 8 | 4.98x / 19.04x / 9173 | 3.21x / 3.53x / 104 |
| wide_object/1MB | 1053128 | 12.32x / 12.32x / 3085 | 4.97x / 13.97x / 13 | 4.97x / 19.02x / 92578 | 3.13x / 3.17x / 840 |
| wide_object/10MB | 10486587 | 12.31x / 12.31x / 30608 | 4.20x / 13.20x / 16 | 4.97x / 19.02x / 921870 | 3.08x / 3.09x / 8070 |
| string_escape_free/1KB | 1093 | 2.45x / 2.45x / 8 | 1.57x / 2.57x / 4 | 1.33x / 4.68x / 24 | 2.29x / 2.50x / 12 |
| string_escape_free/10KB | 10313 | 2.18x / 2.18x / 12 | 1.21x / 2.21x / 4 | 1.17x / 4.24x / 89 | 1.83x / 1.90x / 16 |
| string_escape_free/100KB | 102411 | 1.89x / 1.89x / 15 | 1.12x / 2.12x / 4 | 1.15x / 4.21x / 735 | 1.51x / 1.56x / 19 |
| string_escape_free/1MB | 1048669 | 1.69x / 1.69x / 18 | 1.11x / 10.11x / 6 | 1.15x / 4.21x / 7348 | 1.12x / 1.15x / 24 |
| string_escape_free/10MB | 10485771 | 2.10x / 2.10x / 22 | 1.11x / 10.11x / 6 | 1.15x / 4.21x / 73043 | 1.11x / 1.16x / 47 |
| string_escape_dense/1KB | 1015 | 2.99x / 3.99x / 17 | 1.61x / 2.61x / 4 | 1.03x / 4.23x / 18 | 2.33x / 2.54x / 11 |
| string_escape_dense/10KB | 10493 | 2.14x / 2.22x / 38 | 1.16x / 2.16x / 5 | 0.86x / 3.82x / 37 | 1.81x / 1.84x / 14 |
| string_escape_dense/100KB | 102922 | 2.01x / 2.02x / 244 | 1.04x / 2.04x / 4 | 0.84x / 3.79x / 239 | 1.49x / 1.50x / 17 |
| string_escape_dense/1MB | 1048628 | 2.13x / 2.13x / 2279 | 1.04x / 10.04x / 6 | 0.84x / 3.79x / 2271 | 1.06x / 1.07x / 21 |
| string_escape_dense/10MB | 10485956 | 2.06x / 2.06x / 22595 | 1.03x / 10.03x / 6 | 0.84x / 3.79x / 22582 | 1.04x / 1.05x / 31 |
| number_heavy/1KB | 775 | 9.86x / 9.86x / 15 | 5.09x / 6.09x / 5 | 2.07x / 11.61x / 21 | 3.50x / 3.92x / 16 |
| number_heavy/10KB | 10415 | 9.74x / 9.74x / 92 | 2.53x / 3.53x / 8 | 1.62x / 10.29x / 51 | 2.94x / 2.99x / 21 |
| number_heavy/100KB | 103022 | 9.32x / 9.32x / 846 | 2.26x / 3.26x / 10 | 1.60x / 10.25x / 375 | 2.36x / 2.37x / 27 |
| number_heavy/1MB | 1048621 | 9.45x / 9.45x / 8842 | 3.00x / 12.00x / 16 | 1.63x / 10.35x / 3845 | 2.11x / 2.12x / 54 |
| number_heavy/10MB | 10485904 | 9.54x / 9.54x / 87790 | 2.60x / 11.60x / 19 | 1.63x / 10.33x / 38017 | 2.06x / 2.08x / 254 |

Charted from the rows above (stack order is the same in every chart):

```mermaid
xychart-beta
    title "Resident after parse, entity_heavy/1MB (x input, lower is better)"
    x-axis ["serde_json_bytes", "simd_json", "sonic_rs", "apollo_json"]
    y-axis "resident, x input" 0 --> 11
    bar [10.30, 3.42, 3.00, 2.41]
```

```mermaid
xychart-beta
    title "Peak during parse, entity_heavy/1MB (x input, lower is better)"
    x-axis ["serde_json_bytes", "simd_json", "sonic_rs", "apollo_json"]
    y-axis "peak, x input" 0 --> 14
    bar [10.30, 13.17, 12.00, 2.42]
```

```mermaid
xychart-beta
    title "Resident after parse, entity_heavy/10MB (x input, lower is better)"
    x-axis ["serde_json_bytes", "simd_json", "sonic_rs", "apollo_json"]
    y-axis "resident, x input" 0 --> 11
    bar [10.21, 3.42, 4.20, 2.37]
```

```mermaid
xychart-beta
    title "Peak during parse, entity_heavy/10MB (x input, lower is better)"
    x-axis ["serde_json_bytes", "simd_json", "sonic_rs", "apollo_json"]
    y-axis "peak, x input" 0 --> 14
    bar [10.21, 13.16, 13.20, 2.38]
```

```mermaid
xychart-beta
    title "Resident after parse, deeply_nested/1MB (x input, lower is better)"
    x-axis ["serde_json_bytes", "simd_json", "sonic_rs", "apollo_json"]
    y-axis "resident, x input" 0 --> 100
    bar [97.42, 16.93, 17.00, 6.56]
```

```mermaid
xychart-beta
    title "Allocations per parse, entity_heavy/1MB (log10; counts in table)"
    x-axis ["serde_json_bytes", "simd_json", "sonic_rs", "apollo_json"]
    y-axis "log10(allocations)" 0 --> 5
    bar [4.51, 4.97, 1.23, 1.86]
```

## Isolated sparse mutation on a shared document

| fixture | serde_json_bytes allocated / allocs / resident growth | sonic_rs allocated / allocs / resident growth | simd_json allocated / allocs / resident growth | apollo_json allocated / allocs / resident growth |
|---|---|---|---|---|
| entity_heavy/1MB | 8530.6 KiB / 21278 / 8530.6 KiB | 45.3 KiB / 16 / 45.2 KiB | 3504.2 KiB / 93315 / 3504.1 KiB | 154.8 KiB / 64 / 76.0 KiB |
| entity_heavy/10MB | 85188.0 KiB / 212291 / 85188.0 KiB | 434.3 KiB / 16 / 434.1 KiB | 35002.6 KiB / 931712 / 35002.6 KiB | 1245.3 KiB / 67 / 621.3 KiB |

The stacks span two orders of magnitude, so the charts plot log10 of the
KiB values (exact figures in the table above):

```mermaid
xychart-beta
    title "Isolated 5-write mutation: bytes allocated, entity_heavy/1MB (log10 KiB)"
    x-axis ["serde_json_bytes", "simd_json", "sonic_rs", "apollo_json"]
    y-axis "log10(KiB allocated)" 0 --> 4
    bar [3.93, 3.54, 1.66, 2.19]
```

```mermaid
xychart-beta
    title "Isolated 5-write mutation: resident growth, entity_heavy/1MB (log10 KiB)"
    x-axis ["serde_json_bytes", "simd_json", "sonic_rs", "apollo_json"]
    y-axis "log10(KiB kept)" 0 --> 4
    bar [3.93, 3.54, 1.66, 1.88]
```

## Merge composition overhead (chunks stay alive)

| fixture | serde_json_bytes allocated / allocs / resident growth | sonic_rs allocated / allocs / resident growth | simd_json allocated / allocs / resident growth | apollo_json allocated / allocs / resident growth |
|---|---|---|---|---|
| overlapping_entities/1MB | 19650.6 KiB / 34439 / 6277.7 KiB | 10000.2 KiB / 59025 / 2662.3 KiB | 7977.5 KiB / 103259 / 2869.9 KiB | 4554.9 KiB / 6717 / 1924.3 KiB |
| overlapping_entities/10MB | 196487.4 KiB / 344105 / 62784.8 KiB | 99973.9 KiB / 589881 / 26624.6 KiB | 79777.9 KiB / 1032257 / 28704.2 KiB | 40898.4 KiB / 65940 / 17335.8 KiB |

```mermaid
xychart-beta
    title "8-chunk merge: bytes allocated, overlapping_entities/1MB (KiB, lower is better)"
    x-axis ["serde_json_bytes", "simd_json", "sonic_rs", "apollo_json"]
    y-axis "KiB allocated" 0 --> 20000
    bar [19650.6, 7977.5, 10000.2, 4554.9]
```

```mermaid
xychart-beta
    title "8-chunk merge: resident growth, overlapping_entities/1MB (KiB, lower is better)"
    x-axis ["serde_json_bytes", "simd_json", "sonic_rs", "apollo_json"]
    y-axis "KiB kept" 0 --> 7000
    bar [6277.7, 2869.9, 2662.3, 1924.3]
```

## Cache composition per request (entity_fragments)

| cache | serde_json_bytes allocated / allocs / output resident / pins if evicted | sonic_rs allocated / allocs / output resident / pins if evicted | simd_json allocated / allocs / output resident / pins if evicted | apollo_json allocated / allocs / output resident / pins if evicted |
|---|---|---|---|---|
| entity_cache/1MB | 32.6 KiB / 108 / 24.7 KiB / 922.9 KiB (9%) | 12.9 KiB / 64 / 4.4 KiB / 2966.6 KiB (100%) | 13.9 KiB / 289 / 9.6 KiB / 0.0 KiB (0%) | 18.5 KiB / 96 / 3.2 KiB / 2744.3 KiB (100%) |
| entity_cache/10MB | 32.6 KiB / 108 / 24.7 KiB / 9227.7 KiB (9%) | 12.9 KiB / 64 / 4.4 KiB / 41990.9 KiB (100%) | 13.9 KiB / 289 / 9.6 KiB / 0.0 KiB (0%) | 18.5 KiB / 96 / 3.2 KiB / 25497.9 KiB (100%) |

Per-request cost and pinning at entity granularity, 1MB cache (the table's
column order is serde_json_bytes / sonic_rs / simd_json / apollo_json; the
charts keep the same stack order as every other chart):

```mermaid
xychart-beta
    title "Cache request: bytes allocated, entity_fragments/1MB (KiB, lower is better)"
    x-axis ["serde_json_bytes", "simd_json", "sonic_rs", "apollo_json"]
    y-axis "KiB allocated" 0 --> 35
    bar [32.6, 13.9, 12.9, 18.5]
```

```mermaid
xychart-beta
    title "Cache request: output resident, entity_fragments/1MB (KiB, lower is better)"
    x-axis ["serde_json_bytes", "simd_json", "sonic_rs", "apollo_json"]
    y-axis "KiB kept by the output" 0 --> 25
    bar [24.7, 9.6, 4.4, 3.2]
```

```mermaid
xychart-beta
    title "Cache request: bytes pinned if the cache is evicted, entity_fragments/1MB (KiB)"
    x-axis ["serde_json_bytes", "simd_json", "sonic_rs", "apollo_json"]
    y-axis "KiB pinned" 0 --> 3000
    bar [922.9, 0.0, 2966.6, 2744.3]
```

## Cache composition per request (list_fragments)

| cache | serde_json_bytes allocated / allocs / output resident / pins if evicted | sonic_rs allocated / allocs / output resident / pins if evicted | simd_json allocated / allocs / output resident / pins if evicted | apollo_json allocated / allocs / output resident / pins if evicted |
|---|---|---|---|---|
| entity_cache/1MB | 5797.9 KiB / 13135 / 4774.1 KiB / 461.4 KiB (4%) | 1079.1 KiB / 53 / 54.6 KiB / 1483.3 KiB (50%) | 2858.5 KiB / 49174 / 1838.4 KiB / 0.0 KiB (0%) | 1196.1 KiB / 103 / 79.0 KiB / 1372.1 KiB (50%) |
| entity_cache/10MB | 64128.7 KiB / 131107 / 47744.8 KiB / 4614.0 KiB (4%) | 16899.9 KiB / 57 / 515.4 KiB / 20995.6 KiB (50%) | 34764.7 KiB / 491558 / 18384.5 KiB / 0.0 KiB (0%) | 18728.9 KiB / 111 / 1154.2 KiB / 12749.1 KiB (50%) |

## B5 — pinning amplification (retain 1% of an entity-heavy parse)

Every 100th entity of the parsed document is retained, the document is
dropped, and the counting allocator reports what stays live. Whole-arena
refcounting pins the full arena (the accepted consequence of the design);
`detach()` copies the retained subtrees into minimal arenas and releases the
source, cutting residency to a few multiples of the retained bytes.
`serde_json_bytes` values pin the shared input `Bytes`; `sonic_rs` subtree
handles pin its arena the same way apollo-json's do; `simd_json` values are
deep copies and pin nothing.

| b5_pinning/retain/serde_json_bytes/entity_heavy/100KB | 102529 | 1059 (3 entities) | 111833 | 105.6x |
| b5_pinning/retain/sonic_rs/entity_heavy/100KB | 102529 | 1059 (3 entities) | 364193 | 343.9x |
| b5_pinning/retain/simd_json/entity_heavy/100KB | 102529 | 1059 (3 entities) | 3769 | 3.6x |
| b5_pinning/retain/apollo_json/entity_heavy/100KB | 102529 | 1059 (3 entities) | 340641 | 321.7x |
| b5_pinning/retain_detach/apollo_json/entity_heavy/100KB | 102529 | 1059 (3 entities) | 3963 | 3.7x |
| b5_pinning/retain/serde_json_bytes/entity_heavy/1MB | 1048859 | 10656 (28 entities) | 1138183 | 106.8x |
| b5_pinning/retain/sonic_rs/entity_heavy/1MB | 1048859 | 10656 (28 entities) | 3145883 | 295.2x |
| b5_pinning/retain/simd_json/entity_heavy/1MB | 1048859 | 10656 (28 entities) | 36606 | 3.4x |
| b5_pinning/retain/apollo_json/entity_heavy/1MB | 1048859 | 10658 (28 entities) | 2524939 | 236.9x |
| b5_pinning/retain_detach/apollo_json/entity_heavy/1MB | 1048859 | 10658 (28 entities) | 38886 | 3.6x |
| b5_pinning/retain/serde_json_bytes/entity_heavy/10MB | 10485869 | 103345 (277 entities) | 11349169 | 109.8x |
| b5_pinning/retain/sonic_rs/entity_heavy/10MB | 10485869 | 103345 (277 entities) | 44044093 | 426.2x |
| b5_pinning/retain/simd_json/entity_heavy/10MB | 10485869 | 103345 (277 entities) | 354708 | 3.4x |
| b5_pinning/retain/apollo_json/entity_heavy/10MB | 10485869 | 103408 (277 entities) | 24831889 | 240.1x |
| b5_pinning/retain_detach/apollo_json/entity_heavy/10MB | 10485869 | 103408 (277 entities) | 382579 | 3.7x |

The retain-vs-detach story for apollo-json, from the rows above:

```mermaid
xychart-beta
    title "apollo-json pinned amplification: retain vs retain+detach (x retained bytes)"
    x-axis ["retain 100KB", "retain 1MB", "retain 10MB", "detach 100KB", "detach 1MB", "detach 10MB"]
    y-axis "resident / retained bytes" 0 --> 330
    bar [321.7, 236.9, 240.1, 3.7, 3.6, 3.7]
```
