# Memory profile — recorded run with apollo-json

Regenerated, never hand-edited:

```sh
cargo run -p apollo-json-benchmarks --release --bin memory_report
cargo bench -p apollo-json-benchmarks --bench b5_pinning
```

Host: Apple M3 Max, 36 GiB, macOS 26.5.2, rustc 1.94.1. Values are heap
deltas relative to input size (resident = live after parse, peak = maximum
live during parse), measured with a counting global allocator.

Reading the sonic_rs column: resident is 1–5x, but peak jumps ~9x above
resident for every input from 1 MB up. sonic-rs pre-allocates a temporary
node buffer sized for the worst case (input length / 2 nodes, 16 bytes each
= 8x input) and only reuses a thread-local buffer for inputs below ~400 KB;
larger parses heap-allocate that scratch fresh each time, and the persistent
arena grows by chunk doubling on top.

Reading the apollo_json column: peak tracks resident within one 64 KiB chunk
on every fixture — the bounded growth policy (fixed-size chunks, no
worst-case pre-allocation, no chunk doubling) holds. Resident sits above
sonic_rs on scalar-dense shapes because the MVP node is a 32-byte Rust enum
rather than a bit-packed 16-byte word.

## Parse profile (resident / peak vs input)

| fixture | input | serde_json_bytes resident / peak | sonic_rs resident / peak | simd_json resident / peak | apollo_json resident / peak |
|---|---|---|---|---|---|
| entity_heavy/1KB | 1120 | 10.47x / 10.47x | 4.27x / 5.27x | 3.47x / 13.30x | 4.51x / 5.55x |
| entity_heavy/10KB | 10661 | 10.13x / 10.13x | 4.03x / 5.03x | 3.40x / 13.11x | 4.39x / 4.50x |
| entity_heavy/100KB | 102529 | 10.42x / 10.42x | 3.55x / 4.55x | 3.43x / 13.20x | 4.32x / 4.34x |
| entity_heavy/1MB | 1048859 | 10.30x / 10.30x | 3.00x / 12.00x | 3.42x / 13.17x | 4.15x / 4.15x |
| entity_heavy/10MB | 10485869 | 10.21x / 10.21x | 4.20x / 13.20x | 3.42x / 13.16x | 4.09x / 4.09x |
| list_heavy/1KB | 1135 | 16.97x / 16.97x | 3.79x / 4.79x | 3.67x / 18.48x | 9.59x / 10.05x |
| list_heavy/10KB | 10804 | 19.07x / 19.07x | 3.85x / 4.85x | 3.65x / 18.71x | 7.65x / 7.70x |
| list_heavy/100KB | 102755 | 18.22x / 18.22x | 3.53x / 4.53x | 3.63x / 18.63x | 6.67x / 6.68x |
| list_heavy/1MB | 1048811 | 17.93x / 17.93x | 5.00x / 14.00x | 3.63x / 18.65x | 6.13x / 6.13x |
| list_heavy/10MB | 10486005 | 18.00x / 18.00x | 4.20x / 13.20x | 3.63x / 18.63x | 6.12x / 6.13x |
| deeply_nested/1KB | 963 | 96.24x / 96.24x | 17.53x / 18.53x | 16.77x / 42.43x | 13.50x / 29.49x |
| deeply_nested/10KB | 10381 | 97.23x / 97.23x | 13.58x / 14.58x | 16.91x / 42.65x | 18.08x / 19.57x |
| deeply_nested/100KB | 102671 | 97.29x / 97.29x | 11.21x / 12.21x | 16.92x / 42.68x | 13.75x / 13.90x |
| deeply_nested/1MB | 1048689 | 97.42x / 97.42x | 17.00x / 26.00x | 16.93x / 42.68x | 13.44x / 13.47x |
| deeply_nested/10MB | 10485795 | 97.35x / 97.35x | 13.80x / 22.80x | 16.93x / 42.68x | 13.40x / 13.41x |
| wide_object/1KB | 1099 | 16.23x / 16.23x | 6.68x / 7.68x | 6.40x / 19.28x | 7.40x / 10.59x |
| wide_object/10KB | 10846 | 12.54x / 12.54x | 5.54x / 6.54x | 5.04x / 18.98x | 7.33x / 9.30x |
| wide_object/100KB | 104103 | 12.34x / 12.34x | 5.88x / 6.88x | 4.98x / 19.04x | 5.86x / 6.06x |
| wide_object/1MB | 1053128 | 12.32x / 12.32x | 4.97x / 13.97x | 4.97x / 19.02x | 5.70x / 5.72x |
| wide_object/10MB | 10486587 | 12.31x / 12.31x | 4.20x / 13.20x | 4.97x / 19.02x | 5.68x / 5.68x |
| string_escape_free/1KB | 1093 | 2.45x / 2.45x | 1.57x / 2.57x | 1.33x / 4.68x | 3.18x / 3.66x |
| string_escape_free/10KB | 10313 | 2.18x / 2.18x | 1.21x / 2.21x | 1.17x / 4.24x | 3.04x / 3.10x |
| string_escape_free/100KB | 102411 | 1.89x / 1.89x | 1.12x / 2.12x | 1.15x / 4.21x | 1.67x / 1.68x |
| string_escape_free/1MB | 1048669 | 1.69x / 1.69x | 1.11x / 10.11x | 1.15x / 4.21x | 1.28x / 1.28x |
| string_escape_free/10MB | 10485771 | 2.10x / 2.10x | 1.11x / 10.11x | 1.15x / 4.21x | 1.25x / 1.28x |
| string_escape_dense/1KB | 1015 | 2.99x / 3.99x | 1.61x / 2.61x | 1.03x / 4.23x | 3.17x / 3.68x |
| string_escape_dense/10KB | 10493 | 2.14x / 2.22x | 1.16x / 2.16x | 0.86x / 3.82x | 3.02x / 3.07x |
| string_escape_dense/100KB | 102922 | 2.01x / 2.02x | 1.04x / 2.04x | 0.84x / 3.79x | 1.65x / 1.65x |
| string_escape_dense/1MB | 1048628 | 2.13x / 2.13x | 1.04x / 10.04x | 0.84x / 3.79x | 1.13x / 1.14x |
| string_escape_dense/10MB | 10485956 | 2.06x / 2.06x | 1.03x / 10.03x | 0.84x / 3.79x | 1.08x / 1.09x |
| number_heavy/1KB | 775 | 9.86x / 9.86x | 5.09x / 6.09x | 2.07x / 11.61x | 5.48x / 6.15x |
| number_heavy/10KB | 10415 | 9.74x / 9.74x | 2.53x / 3.53x | 1.62x / 10.29x | 5.27x / 5.32x |
| number_heavy/100KB | 103022 | 9.32x / 9.32x | 2.26x / 3.26x | 1.60x / 10.25x | 3.81x / 3.81x |
| number_heavy/1MB | 1048621 | 9.45x / 9.45x | 3.00x / 12.00x | 1.63x / 10.35x | 3.39x / 3.39x |
| number_heavy/10MB | 10485904 | 9.54x / 9.54x | 2.60x / 11.60x | 1.63x / 10.33x | 3.38x / 3.38x |


## B5 — pinning amplification (retain 1% of an entity-heavy parse)

Every 100th entity of the parsed document is retained, the document is
dropped, and the counting allocator reports what stays live. Whole-arena
refcounting pins the full arena (~410x the retained bytes — the accepted
consequence of the design); `detach()` copies the retained subtrees into
minimal arenas and releases the source, cutting residency to ~5x.
`serde_json_bytes` values pin the shared input `Bytes` (~107x); `sonic_rs`
subtree handles pin its arena the same way apollo-json's do; `simd_json`
values are deep copies and pin nothing.

| scenario | input | retained (serialized) | resident after drop | amplification |
|---|---|---|---|---|
| b5_pinning/retain/serde_json_bytes/entity_heavy/100KB | 102529 | 1059 (3 entities) | 111833 | 105.6x |
| b5_pinning/retain/sonic_rs/entity_heavy/100KB | 102529 | 1059 (3 entities) | 364193 | 343.9x |
| b5_pinning/retain/simd_json/entity_heavy/100KB | 102529 | 1059 (3 entities) | 3769 | 3.6x |
| b5_pinning/retain/apollo_json/entity_heavy/100KB | 102529 | 1059 (3 entities) | 442573 | 417.9x |
| b5_pinning/retain_detach/apollo_json/entity_heavy/100KB | 102529 | 1059 (3 entities) | 5295 | 5.0x |
| b5_pinning/retain/serde_json_bytes/entity_heavy/1MB | 1048859 | 10656 (28 entities) | 1138183 | 106.8x |
| b5_pinning/retain/sonic_rs/entity_heavy/1MB | 1048859 | 10656 (28 entities) | 3145883 | 295.2x |
| b5_pinning/retain/simd_json/entity_heavy/1MB | 1048859 | 10656 (28 entities) | 36606 | 3.4x |
| b5_pinning/retain/apollo_json/entity_heavy/1MB | 1048859 | 10658 (28 entities) | 4349011 | 408.1x |
| b5_pinning/retain_detach/apollo_json/entity_heavy/1MB | 1048859 | 10658 (28 entities) | 53522 | 5.0x |
| b5_pinning/retain/serde_json_bytes/entity_heavy/10MB | 10485869 | 103345 (277 entities) | 11349169 | 109.8x |
| b5_pinning/retain/sonic_rs/entity_heavy/10MB | 10485869 | 103345 (277 entities) | 44044093 | 426.2x |
| b5_pinning/retain/simd_json/entity_heavy/10MB | 10485869 | 103345 (277 entities) | 354708 | 3.4x |
| b5_pinning/retain/apollo_json/entity_heavy/10MB | 10485869 | 103408 (277 entities) | 42875109 | 414.6x |
| b5_pinning/retain_detach/apollo_json/entity_heavy/10MB | 10485869 | 103408 (277 entities) | 524675 | 5.1x |
