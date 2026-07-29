# Memory profile — recorded run with apollo-json

Regenerated, never hand-edited:

```sh
cargo run -p apollo-json-benchmarks --release --bin memory_report
cargo bench -p apollo-json-benchmarks --bench b5_pinning
```

Host: Apple M3 Max, 36 GiB, macOS 26.5.2, rustc 1.94.1. Resident and peak
are heap deltas relative to input size (resident = live after parse, peak =
maximum live during parse); allocs is the number of heap allocations the
parse performs (including the input buffer handed to it). Measured with a
counting global allocator.

Reading the sonic_rs column: resident is 1–5x, but peak jumps ~9x above
resident for every input from 1 MB up. sonic-rs pre-allocates a temporary
node buffer sized for the worst case (input length / 2 nodes, 16 bytes each
= 8x input) and only reuses a thread-local buffer for inputs below ~400 KB;
larger parses heap-allocate that scratch fresh each time, and the persistent
arena grows by chunk doubling on top.

Reading the apollo_json column: peak tracks resident within one chunk on
every fixture (the bounded growth policy holds), and a parse performs tens
to a few hundred allocations — the arena's fixed-size chunks plus scratch —
where the per-value stacks perform one per container or string.

## Parse profile (resident / peak / allocations vs input)

| fixture | input | serde_json_bytes resident / peak / allocs | sonic_rs resident / peak / allocs | simd_json resident / peak / allocs | apollo_json resident / peak / allocs |
|---|---|---|---|---|---|
| entity_heavy/1KB | 1120 | 10.47x / 10.47x / 39 | 4.27x / 5.27x / 6 | 3.47x / 13.30x / 111 | 3.10x / 3.80x / 22 |
| entity_heavy/10KB | 10661 | 10.13x / 10.13x / 331 | 4.03x / 5.03x / 9 | 3.40x / 13.11x / 954 | 2.70x / 2.78x / 30 |
| entity_heavy/100KB | 102529 | 10.42x / 10.42x / 3186 | 3.55x / 4.55x / 12 | 3.43x / 13.20x / 9176 | 3.32x / 3.35x / 44 |
| entity_heavy/1MB | 1048859 | 10.30x / 10.30x / 32377 | 3.00x / 12.00x / 17 | 3.42x / 13.17x / 93319 | 2.41x / 2.42x / 75 |
| entity_heavy/10MB | 10485869 | 10.21x / 10.21x / 322961 | 4.20x / 13.20x / 21 | 3.42x / 13.16x / 931716 | 2.37x / 2.38x / 312 |
| list_heavy/1KB | 1135 | 16.97x / 16.97x / 18 | 3.79x / 4.79x / 5 | 3.67x / 18.48x / 54 | 5.52x / 6.12x / 21 |
| list_heavy/10KB | 10804 | 19.07x / 19.07x / 132 | 3.85x / 4.85x / 7 | 3.65x / 18.71x / 354 | 4.82x / 4.88x / 24 |
| list_heavy/100KB | 102755 | 18.22x / 18.22x / 1055 | 3.53x / 4.53x / 10 | 3.63x / 18.63x / 3274 | 3.56x / 3.58x / 31 |
| list_heavy/1MB | 1048811 | 17.93x / 17.93x / 10500 | 5.00x / 14.00x / 16 | 3.63x / 18.65x / 33001 | 3.36x / 3.37x / 81 |
| list_heavy/10MB | 10486005 | 18.00x / 18.00x / 104949 | 4.20x / 13.20x / 20 | 3.63x / 18.63x / 331028 | 3.28x / 3.29x / 500 |
| deeply_nested/1KB | 963 | 96.24x / 96.24x / 355 | 17.53x / 18.53x / 8 | 16.77x / 42.43x / 599 | 7.09x / 16.56x / 27 |
| deeply_nested/10KB | 10381 | 97.23x / 97.23x / 3838 | 13.58x / 14.58x / 11 | 16.91x / 42.65x / 6399 | 7.98x / 8.87x / 38 |
| deeply_nested/100KB | 102671 | 97.29x / 97.29x / 37945 | 11.21x / 12.21x / 14 | 16.92x / 42.68x / 63239 | 7.55x / 7.65x / 54 |
| deeply_nested/1MB | 1048689 | 97.42x / 97.42x / 387515 | 17.00x / 26.00x / 20 | 16.93x / 42.68x / 645849 | 6.56x / 6.59x / 159 |
| deeply_nested/10MB | 10485795 | 97.35x / 97.35x / 3874652 | 13.80x / 22.80x / 23 | 16.93x / 42.68x / 6457739 | 6.47x / 6.48x / 1101 |
| wide_object/1KB | 1099 | 16.23x / 16.23x / 27 | 6.68x / 7.68x / 5 | 6.40x / 19.28x / 115 | 5.17x / 6.77x / 25 |
| wide_object/10KB | 10846 | 12.54x / 12.54x / 39 | 5.54x / 6.54x / 5 | 5.04x / 18.98x / 972 | 4.86x / 6.00x / 37 |
| wide_object/100KB | 104103 | 12.34x / 12.34x / 314 | 5.88x / 6.88x / 8 | 4.98x / 19.04x / 9173 | 3.21x / 3.57x / 112 |
| wide_object/1MB | 1053128 | 12.32x / 12.32x / 3085 | 4.97x / 13.97x / 13 | 4.97x / 19.02x / 92578 | 3.13x / 3.17x / 848 |
| wide_object/10MB | 10486587 | 12.31x / 12.31x / 30608 | 4.20x / 13.20x / 16 | 4.97x / 19.02x / 921870 | 3.08x / 3.09x / 8078 |
| string_escape_free/1KB | 1093 | 2.45x / 2.45x / 8 | 1.57x / 2.57x / 4 | 1.33x / 4.68x / 24 | 2.28x / 2.47x / 13 |
| string_escape_free/10KB | 10313 | 2.18x / 2.18x / 12 | 1.21x / 2.21x / 4 | 1.17x / 4.24x / 89 | 1.83x / 1.90x / 17 |
| string_escape_free/100KB | 102411 | 1.89x / 1.89x / 15 | 1.12x / 2.12x / 4 | 1.15x / 4.21x / 735 | 1.51x / 1.56x / 20 |
| string_escape_free/1MB | 1048669 | 1.69x / 1.69x / 18 | 1.11x / 10.11x / 6 | 1.15x / 4.21x / 7348 | 1.12x / 1.15x / 25 |
| string_escape_free/10MB | 10485771 | 2.10x / 2.10x / 22 | 1.11x / 10.11x / 6 | 1.15x / 4.21x / 73043 | 1.11x / 1.16x / 48 |
| string_escape_dense/1KB | 1015 | 2.99x / 3.99x / 17 | 1.61x / 2.61x / 4 | 1.03x / 4.23x / 18 | 2.32x / 2.51x / 12 |
| string_escape_dense/10KB | 10493 | 2.14x / 2.22x / 38 | 1.16x / 2.16x / 5 | 0.86x / 3.82x / 37 | 1.81x / 1.84x / 15 |
| string_escape_dense/100KB | 102922 | 2.01x / 2.02x / 244 | 1.04x / 2.04x / 4 | 0.84x / 3.79x / 239 | 1.49x / 1.50x / 18 |
| string_escape_dense/1MB | 1048628 | 2.13x / 2.13x / 2279 | 1.04x / 10.04x / 6 | 0.84x / 3.79x / 2271 | 1.06x / 1.07x / 22 |
| string_escape_dense/10MB | 10485956 | 2.06x / 2.06x / 22595 | 1.03x / 10.03x / 6 | 0.84x / 3.79x / 22582 | 1.04x / 1.05x / 32 |
| number_heavy/1KB | 775 | 9.86x / 9.86x / 15 | 5.09x / 6.09x / 5 | 2.07x / 11.61x / 21 | 3.49x / 3.88x / 17 |
| number_heavy/10KB | 10415 | 9.74x / 9.74x / 92 | 2.53x / 3.53x / 8 | 1.62x / 10.29x / 51 | 2.94x / 2.99x / 22 |
| number_heavy/100KB | 103022 | 9.32x / 9.32x / 846 | 2.26x / 3.26x / 10 | 1.60x / 10.25x / 375 | 2.36x / 2.37x / 28 |
| number_heavy/1MB | 1048621 | 9.45x / 9.45x / 8842 | 3.00x / 12.00x / 16 | 1.63x / 10.35x / 3845 | 2.11x / 2.12x / 55 |
| number_heavy/10MB | 10485904 | 9.54x / 9.54x / 87790 | 2.60x / 11.60x / 19 | 1.63x / 10.33x / 38017 | 2.06x / 2.08x / 255 |


## B5 — pinning amplification (retain 1% of an entity-heavy parse)

Every 100th entity of the parsed document is retained, the document is
dropped, and the counting allocator reports what stays live. Whole-arena
refcounting pins the full arena (the accepted consequence of the design);
`detach()` copies the retained subtrees into minimal arenas and releases the
source, cutting residency to a few multiples of the retained bytes.
`serde_json_bytes` values pin the shared input `Bytes`; `sonic_rs` subtree
handles pin its arena the same way apollo-json's do; `simd_json` values are
deep copies and pin nothing.

| scenario | input | retained (serialized) | resident after drop | amplification |
|---|---|---|---|---|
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
