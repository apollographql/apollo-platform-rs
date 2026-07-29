# Benchmark results — recorded run with apollo-json

Regenerated, never hand-edited (see README.md → "Recording results").

## Host

- CPU: Apple M3 Max (aarch64, NEON)
- Memory: 36 GiB
- OS: macOS 26.5.2
- Toolchain: rustc 1.94.1
- Command: `cargo bench -p apollo-json-benchmarks` (default `RUSTFLAGS`; NEON needs no `target-cpu` flag)

Stacks measured: `apollo-json` 0.1.0, `serde_json_bytes` 0.2.5
(`preserve_order`), `sonic-rs` 0.5, `simd-json` 0.17. The apollo-json parser
is portable Rust without SIMD intrinsics (vectorized scanning goes through
`memchr` and `simdutf8` plus word-at-a-time skips); `b1_split` separates the
parse and serialize sides. B2 measures each stack's native fold of all eight
chunks into one document. B5 reports memory rather than time and is recorded
in `MEMORY.md`.

| Benchmark | Median | Throughput |
|---|---|---|
| b1_pass_through/sparse_mutation/apollo_json/deeply_nested/100KB | 1.24 ms | 79 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/deeply_nested/10KB | 124.37 µs | 80 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/deeply_nested/10MB | 131.21 ms | 76 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/deeply_nested/1KB | 14.06 µs | 65 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/deeply_nested/1MB | 13.00 ms | 77 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/entity_heavy/100KB | 233.54 µs | 419 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/entity_heavy/10KB | 25.31 µs | 402 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/entity_heavy/10MB | 25.78 ms | 388 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/entity_heavy/1KB | 5.09 µs | 210 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/entity_heavy/1MB | 2.39 ms | 418 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/list_heavy/100KB | 396.18 µs | 247 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/list_heavy/10KB | 26.27 µs | 392 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/list_heavy/10MB | 56.40 ms | 177 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/list_heavy/1KB | 5.11 µs | 212 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/list_heavy/1MB | 5.43 ms | 184 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/number_heavy/100KB | 228.22 µs | 430 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/number_heavy/10KB | 17.97 µs | 553 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/number_heavy/10MB | 31.57 ms | 317 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/number_heavy/1KB | 2.43 µs | 304 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/number_heavy/1MB | 3.13 ms | 320 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/string_escape_dense/100KB | 90.75 µs | 1082 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/string_escape_dense/10KB | 13.42 µs | 745 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/string_escape_dense/10MB | 16.61 ms | 602 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/string_escape_dense/1KB | 3.35 µs | 289 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/string_escape_dense/1MB | 1.50 ms | 667 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/string_escape_free/100KB | 59.97 µs | 1629 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/string_escape_free/10KB | 8.15 µs | 1207 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/string_escape_free/10MB | 6.27 ms | 1594 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/string_escape_free/1KB | 2.79 µs | 373 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/string_escape_free/1MB | 595.50 µs | 1679 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/wide_object/100KB | 521.52 µs | 190 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/wide_object/10KB | 55.56 µs | 186 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/wide_object/10MB | 54.99 ms | 182 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/wide_object/1KB | 7.74 µs | 135 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/wide_object/1MB | 5.56 ms | 181 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/deeply_nested/100KB | 2.88 ms | 34 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/deeply_nested/10KB | 252.68 µs | 39 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/deeply_nested/10MB | 874.81 ms | 11 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/deeply_nested/1KB | 21.77 µs | 42 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/deeply_nested/1MB | 84.82 ms | 12 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/entity_heavy/100KB | 483.30 µs | 202 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/entity_heavy/10KB | 48.26 µs | 211 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/entity_heavy/10MB | 50.90 ms | 196 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/entity_heavy/1KB | 5.55 µs | 193 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/entity_heavy/1MB | 4.81 ms | 208 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/list_heavy/100KB | 506.97 µs | 193 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/list_heavy/10KB | 45.22 µs | 228 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/list_heavy/10MB | 68.73 ms | 146 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/list_heavy/1KB | 5.35 µs | 202 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/list_heavy/1MB | 6.04 ms | 166 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/number_heavy/100KB | 346.82 µs | 283 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/number_heavy/10KB | 33.01 µs | 301 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/number_heavy/10MB | 45.58 ms | 219 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/number_heavy/1KB | 3.15 µs | 235 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/number_heavy/1MB | 4.02 ms | 249 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/string_escape_dense/100KB | 246.06 µs | 399 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/string_escape_dense/10KB | 18.11 µs | 553 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/string_escape_dense/10MB | 36.44 ms | 274 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/string_escape_dense/1KB | 1.99 µs | 487 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/string_escape_dense/1MB | 3.39 ms | 295 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/string_escape_free/100KB | 66.00 µs | 1480 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/string_escape_free/10KB | 7.70 µs | 1277 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/string_escape_free/10MB | 9.55 ms | 1047 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/string_escape_free/1KB | 1.38 µs | 756 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/string_escape_free/1MB | 725.75 µs | 1378 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/wide_object/100KB | 601.97 µs | 165 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/wide_object/10KB | 62.93 µs | 164 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/wide_object/10MB | 64.42 ms | 155 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/wide_object/1KB | 6.94 µs | 151 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/wide_object/1MB | 6.64 ms | 151 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/deeply_nested/100KB | 1.89 ms | 52 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/deeply_nested/10KB | 186.27 µs | 53 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/deeply_nested/10MB | 217.07 ms | 46 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/deeply_nested/1KB | 16.46 µs | 56 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/deeply_nested/1MB | 21.01 ms | 48 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/entity_heavy/100KB | 370.10 µs | 264 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/entity_heavy/10KB | 35.96 µs | 283 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/entity_heavy/10MB | 41.86 ms | 239 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/entity_heavy/1KB | 4.28 µs | 249 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/entity_heavy/1MB | 3.82 ms | 262 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/list_heavy/100KB | 454.98 µs | 215 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/list_heavy/10KB | 35.78 µs | 288 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/list_heavy/10MB | 60.64 ms | 165 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/list_heavy/1KB | 4.48 µs | 242 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/list_heavy/1MB | 5.48 ms | 183 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/number_heavy/100KB | 310.83 µs | 316 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/number_heavy/10KB | 28.85 µs | 344 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/number_heavy/10MB | 41.32 ms | 242 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/number_heavy/1KB | 2.93 µs | 252 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/number_heavy/1MB | 3.95 ms | 253 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/string_escape_dense/100KB | 136.84 µs | 717 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/string_escape_dense/10KB | 12.84 µs | 779 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/string_escape_dense/10MB | 25.74 ms | 388 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/string_escape_dense/1KB | 1.36 µs | 712 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/string_escape_dense/1MB | 2.31 ms | 433 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/string_escape_free/100KB | 57.79 µs | 1690 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/string_escape_free/10KB | 5.84 µs | 1685 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/string_escape_free/10MB | 8.55 ms | 1169 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/string_escape_free/1KB | 1.15 µs | 910 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/string_escape_free/1MB | 682.53 µs | 1465 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/wide_object/100KB | 502.79 µs | 197 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/wide_object/10KB | 51.94 µs | 199 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/wide_object/10MB | 60.03 ms | 167 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/wide_object/1KB | 6.31 µs | 166 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/wide_object/1MB | 5.45 ms | 184 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/deeply_nested/100KB | 2.65 ms | 37 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/deeply_nested/10KB | 271.28 µs | 36 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/deeply_nested/10MB | 313.18 ms | 32 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/deeply_nested/1KB | 24.94 µs | 37 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/deeply_nested/1MB | 28.84 ms | 35 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/entity_heavy/100KB | 173.71 µs | 563 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/entity_heavy/10KB | 19.41 µs | 524 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/entity_heavy/10MB | 19.02 ms | 526 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/entity_heavy/1KB | 3.59 µs | 297 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/entity_heavy/1MB | 1.73 ms | 579 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/list_heavy/100KB | 335.98 µs | 292 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/list_heavy/10KB | 29.30 µs | 352 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/list_heavy/10MB | 41.47 ms | 241 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/list_heavy/1KB | 4.85 µs | 223 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/list_heavy/1MB | 3.79 ms | 264 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/number_heavy/100KB | 393.31 µs | 250 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/number_heavy/10KB | 37.59 µs | 264 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/number_heavy/10MB | 46.84 ms | 214 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/number_heavy/1KB | 3.41 µs | 217 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/number_heavy/1MB | 4.43 ms | 226 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/string_escape_dense/100KB | 160.81 µs | 610 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/string_escape_dense/10KB | 16.33 µs | 613 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/string_escape_dense/10MB | 27.50 ms | 364 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/string_escape_dense/1KB | 1.96 µs | 495 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/string_escape_dense/1MB | 2.42 ms | 413 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/string_escape_free/100KB | 27.19 µs | 3591 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/string_escape_free/10KB | 3.72 µs | 2644 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/string_escape_free/10MB | 4.51 ms | 2218 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/string_escape_free/1KB | 1.31 µs | 793 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/string_escape_free/1MB | 290.05 µs | 3448 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/wide_object/100KB | 278.32 µs | 357 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/wide_object/10KB | 38.06 µs | 272 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/wide_object/10MB | 32.43 ms | 308 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/wide_object/1KB | 5.13 µs | 204 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/wide_object/1MB | 3.12 ms | 322 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/deeply_nested/100KB | 741.57 µs | 132 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/deeply_nested/10KB | 74.01 µs | 134 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/deeply_nested/10MB | 78.69 ms | 127 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/deeply_nested/1KB | 7.85 µs | 117 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/deeply_nested/1MB | 8.04 ms | 124 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/entity_heavy/100KB | 225.70 µs | 433 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/entity_heavy/10KB | 22.33 µs | 455 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/entity_heavy/10MB | 23.35 ms | 428 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/entity_heavy/1KB | 2.81 µs | 380 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/entity_heavy/1MB | 2.33 ms | 429 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/list_heavy/100KB | 372.37 µs | 263 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/list_heavy/10KB | 23.89 µs | 431 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/list_heavy/10MB | 55.03 ms | 182 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/list_heavy/1KB | 3.06 µs | 354 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/list_heavy/1MB | 5.38 ms | 186 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/number_heavy/100KB | 183.03 µs | 537 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/number_heavy/10KB | 13.86 µs | 717 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/number_heavy/10MB | 27.64 ms | 362 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/number_heavy/1KB | 1.60 µs | 461 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/number_heavy/1MB | 2.68 ms | 373 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/string_escape_dense/100KB | 85.21 µs | 1152 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/string_escape_dense/10KB | 8.64 µs | 1158 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/string_escape_dense/10MB | 17.13 ms | 584 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/string_escape_dense/1KB | 1.13 µs | 858 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/string_escape_dense/1MB | 1.51 ms | 660 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/string_escape_free/100KB | 58.10 µs | 1681 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/string_escape_free/10KB | 6.27 µs | 1569 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/string_escape_free/10MB | 6.20 ms | 1614 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/string_escape_free/1KB | 984 ns | 1059 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/string_escape_free/1MB | 589.62 µs | 1696 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/wide_object/100KB | 509.37 µs | 195 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/wide_object/10KB | 51.07 µs | 203 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/wide_object/10MB | 56.32 ms | 178 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/wide_object/1KB | 4.62 µs | 227 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/wide_object/1MB | 5.47 ms | 184 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/deeply_nested/100KB | 2.47 ms | 40 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/deeply_nested/10KB | 235.76 µs | 42 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/deeply_nested/10MB | 627.31 ms | 16 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/deeply_nested/1KB | 21.30 µs | 43 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/deeply_nested/1MB | 67.88 ms | 15 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/entity_heavy/100KB | 469.49 µs | 208 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/entity_heavy/10KB | 47.41 µs | 214 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/entity_heavy/10MB | 51.61 ms | 194 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/entity_heavy/1KB | 5.05 µs | 211 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/entity_heavy/1MB | 4.77 ms | 210 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/list_heavy/100KB | 504.04 µs | 194 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/list_heavy/10KB | 43.93 µs | 235 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/list_heavy/10MB | 67.11 ms | 149 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/list_heavy/1KB | 4.77 µs | 227 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/list_heavy/1MB | 6.35 ms | 158 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/number_heavy/100KB | 336.18 µs | 292 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/number_heavy/10KB | 31.20 µs | 318 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/number_heavy/10MB | 41.35 ms | 242 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/number_heavy/1KB | 2.80 µs | 264 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/number_heavy/1MB | 3.90 ms | 256 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/string_escape_dense/100KB | 261.70 µs | 375 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/string_escape_dense/10KB | 19.34 µs | 518 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/string_escape_dense/10MB | 36.27 ms | 276 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/string_escape_dense/1KB | 2.35 µs | 411 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/string_escape_dense/1MB | 3.36 ms | 298 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/string_escape_free/100KB | 65.94 µs | 1481 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/string_escape_free/10KB | 7.55 µs | 1302 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/string_escape_free/10MB | 9.42 ms | 1062 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/string_escape_free/1KB | 1.22 µs | 857 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/string_escape_free/1MB | 736.80 µs | 1357 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/wide_object/100KB | 613.81 µs | 162 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/wide_object/10KB | 62.12 µs | 167 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/wide_object/10MB | 66.08 ms | 151 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/wide_object/1KB | 6.63 µs | 158 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/wide_object/1MB | 6.46 ms | 156 MiB/s |
| b1_pass_through/zero_mutation/simd_json/deeply_nested/100KB | 1.77 ms | 55 MiB/s |
| b1_pass_through/zero_mutation/simd_json/deeply_nested/10KB | 180.85 µs | 55 MiB/s |
| b1_pass_through/zero_mutation/simd_json/deeply_nested/10MB | 200.84 ms | 50 MiB/s |
| b1_pass_through/zero_mutation/simd_json/deeply_nested/1KB | 15.29 µs | 60 MiB/s |
| b1_pass_through/zero_mutation/simd_json/deeply_nested/1MB | 19.42 ms | 52 MiB/s |
| b1_pass_through/zero_mutation/simd_json/entity_heavy/100KB | 370.81 µs | 264 MiB/s |
| b1_pass_through/zero_mutation/simd_json/entity_heavy/10KB | 35.81 µs | 284 MiB/s |
| b1_pass_through/zero_mutation/simd_json/entity_heavy/10MB | 42.34 ms | 236 MiB/s |
| b1_pass_through/zero_mutation/simd_json/entity_heavy/1KB | 3.92 µs | 272 MiB/s |
| b1_pass_through/zero_mutation/simd_json/entity_heavy/1MB | 3.82 ms | 262 MiB/s |
| b1_pass_through/zero_mutation/simd_json/list_heavy/100KB | 423.89 µs | 231 MiB/s |
| b1_pass_through/zero_mutation/simd_json/list_heavy/10KB | 35.80 µs | 288 MiB/s |
| b1_pass_through/zero_mutation/simd_json/list_heavy/10MB | 59.21 ms | 169 MiB/s |
| b1_pass_through/zero_mutation/simd_json/list_heavy/1KB | 4.01 µs | 270 MiB/s |
| b1_pass_through/zero_mutation/simd_json/list_heavy/1MB | 5.46 ms | 183 MiB/s |
| b1_pass_through/zero_mutation/simd_json/number_heavy/100KB | 291.45 µs | 337 MiB/s |
| b1_pass_through/zero_mutation/simd_json/number_heavy/10KB | 26.82 µs | 370 MiB/s |
| b1_pass_through/zero_mutation/simd_json/number_heavy/10MB | 41.11 ms | 243 MiB/s |
| b1_pass_through/zero_mutation/simd_json/number_heavy/1KB | 2.48 µs | 298 MiB/s |
| b1_pass_through/zero_mutation/simd_json/number_heavy/1MB | 3.67 ms | 273 MiB/s |
| b1_pass_through/zero_mutation/simd_json/string_escape_dense/100KB | 131.00 µs | 749 MiB/s |
| b1_pass_through/zero_mutation/simd_json/string_escape_dense/10KB | 13.57 µs | 738 MiB/s |
| b1_pass_through/zero_mutation/simd_json/string_escape_dense/10MB | 25.25 ms | 396 MiB/s |
| b1_pass_through/zero_mutation/simd_json/string_escape_dense/1KB | 1.63 µs | 593 MiB/s |
| b1_pass_through/zero_mutation/simd_json/string_escape_dense/1MB | 2.20 ms | 455 MiB/s |
| b1_pass_through/zero_mutation/simd_json/string_escape_free/100KB | 56.57 µs | 1727 MiB/s |
| b1_pass_through/zero_mutation/simd_json/string_escape_free/10KB | 5.69 µs | 1728 MiB/s |
| b1_pass_through/zero_mutation/simd_json/string_escape_free/10MB | 8.63 ms | 1158 MiB/s |
| b1_pass_through/zero_mutation/simd_json/string_escape_free/1KB | 927 ns | 1125 MiB/s |
| b1_pass_through/zero_mutation/simd_json/string_escape_free/1MB | 678.85 µs | 1473 MiB/s |
| b1_pass_through/zero_mutation/simd_json/wide_object/100KB | 502.61 µs | 198 MiB/s |
| b1_pass_through/zero_mutation/simd_json/wide_object/10KB | 50.63 µs | 204 MiB/s |
| b1_pass_through/zero_mutation/simd_json/wide_object/10MB | 58.90 ms | 170 MiB/s |
| b1_pass_through/zero_mutation/simd_json/wide_object/1KB | 5.60 µs | 187 MiB/s |
| b1_pass_through/zero_mutation/simd_json/wide_object/1MB | 5.49 ms | 183 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/deeply_nested/100KB | 733.69 µs | 133 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/deeply_nested/10KB | 73.56 µs | 135 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/deeply_nested/10MB | 83.38 ms | 120 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/deeply_nested/1KB | 7.18 µs | 128 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/deeply_nested/1MB | 7.63 ms | 131 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/entity_heavy/100KB | 169.65 µs | 576 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/entity_heavy/10KB | 16.89 µs | 602 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/entity_heavy/10MB | 19.44 ms | 514 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/entity_heavy/1KB | 1.96 µs | 544 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/entity_heavy/1MB | 1.68 ms | 596 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/list_heavy/100KB | 313.22 µs | 313 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/list_heavy/10KB | 26.80 µs | 385 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/list_heavy/10MB | 39.38 ms | 254 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/list_heavy/1KB | 2.85 µs | 380 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/list_heavy/1MB | 3.82 ms | 262 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/number_heavy/100KB | 243.11 µs | 404 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/number_heavy/10KB | 21.84 µs | 455 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/number_heavy/10MB | 30.12 ms | 332 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/number_heavy/1KB | 1.83 µs | 403 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/number_heavy/1MB | 2.87 ms | 348 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/string_escape_dense/100KB | 159.97 µs | 614 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/string_escape_dense/10KB | 16.48 µs | 607 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/string_escape_dense/10MB | 26.70 ms | 375 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/string_escape_dense/1KB | 1.72 µs | 564 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/string_escape_dense/1MB | 2.29 ms | 436 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/string_escape_free/100KB | 21.93 µs | 4454 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/string_escape_free/10KB | 2.54 µs | 3866 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/string_escape_free/10MB | 3.61 ms | 2766 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/string_escape_free/1KB | 534 ns | 1953 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/string_escape_free/1MB | 245.64 µs | 4071 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/wide_object/100KB | 267.27 µs | 371 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/wide_object/10KB | 26.03 µs | 397 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/wide_object/10MB | 31.86 ms | 314 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/wide_object/1KB | 2.81 µs | 372 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/wide_object/1MB | 3.03 ms | 331 MiB/s |
| b1_split/parse_only/apollo_json/deeply_nested/100KB | 436.24 µs | 224 MiB/s |
| b1_split/parse_only/apollo_json/deeply_nested/10KB | 46.08 µs | 215 MiB/s |
| b1_split/parse_only/apollo_json/deeply_nested/10MB | 45.63 ms | 219 MiB/s |
| b1_split/parse_only/apollo_json/deeply_nested/1KB | 5.15 µs | 178 MiB/s |
| b1_split/parse_only/apollo_json/deeply_nested/1MB | 4.50 ms | 222 MiB/s |
| b1_split/parse_only/apollo_json/entity_heavy/100KB | 147.48 µs | 663 MiB/s |
| b1_split/parse_only/apollo_json/entity_heavy/10KB | 15.27 µs | 666 MiB/s |
| b1_split/parse_only/apollo_json/entity_heavy/10MB | 14.92 ms | 670 MiB/s |
| b1_split/parse_only/apollo_json/entity_heavy/1KB | 1.95 µs | 548 MiB/s |
| b1_split/parse_only/apollo_json/entity_heavy/1MB | 1.50 ms | 666 MiB/s |
| b1_split/parse_only/apollo_json/list_heavy/100KB | 194.51 µs | 504 MiB/s |
| b1_split/parse_only/apollo_json/list_heavy/10KB | 13.86 µs | 743 MiB/s |
| b1_split/parse_only/apollo_json/list_heavy/10MB | 25.93 ms | 386 MiB/s |
| b1_split/parse_only/apollo_json/list_heavy/1KB | 1.88 µs | 575 MiB/s |
| b1_split/parse_only/apollo_json/list_heavy/1MB | 2.52 ms | 397 MiB/s |
| b1_split/parse_only/apollo_json/number_heavy/100KB | 92.44 µs | 1063 MiB/s |
| b1_split/parse_only/apollo_json/number_heavy/10KB | 7.99 µs | 1243 MiB/s |
| b1_split/parse_only/apollo_json/number_heavy/10MB | 13.05 ms | 766 MiB/s |
| b1_split/parse_only/apollo_json/number_heavy/1KB | 960 ns | 770 MiB/s |
| b1_split/parse_only/apollo_json/number_heavy/1MB | 1.25 ms | 798 MiB/s |
| b1_split/parse_only/apollo_json/string_escape_dense/100KB | 81.17 µs | 1209 MiB/s |
| b1_split/parse_only/apollo_json/string_escape_dense/10KB | 8.05 µs | 1243 MiB/s |
| b1_split/parse_only/apollo_json/string_escape_dense/10MB | 16.23 ms | 616 MiB/s |
| b1_split/parse_only/apollo_json/string_escape_dense/1KB | 920 ns | 1052 MiB/s |
| b1_split/parse_only/apollo_json/string_escape_dense/1MB | 1.49 ms | 669 MiB/s |
| b1_split/parse_only/apollo_json/string_escape_free/100KB | 51.18 µs | 1908 MiB/s |
| b1_split/parse_only/apollo_json/string_escape_free/10KB | 5.29 µs | 1858 MiB/s |
| b1_split/parse_only/apollo_json/string_escape_free/10MB | 5.29 ms | 1890 MiB/s |
| b1_split/parse_only/apollo_json/string_escape_free/1KB | 716 ns | 1457 MiB/s |
| b1_split/parse_only/apollo_json/string_escape_free/1MB | 522.76 µs | 1913 MiB/s |
| b1_split/parse_only/apollo_json/wide_object/100KB | 405.42 µs | 245 MiB/s |
| b1_split/parse_only/apollo_json/wide_object/10KB | 41.50 µs | 249 MiB/s |
| b1_split/parse_only/apollo_json/wide_object/10MB | 41.81 ms | 239 MiB/s |
| b1_split/parse_only/apollo_json/wide_object/1KB | 3.70 µs | 283 MiB/s |
| b1_split/parse_only/apollo_json/wide_object/1MB | 4.17 ms | 241 MiB/s |
| b1_split/parse_only/serde_json_bytes/deeply_nested/100KB | 1.37 ms | 71 MiB/s |
| b1_split/parse_only/serde_json_bytes/deeply_nested/10KB | 140.20 µs | 71 MiB/s |
| b1_split/parse_only/serde_json_bytes/deeply_nested/10MB | 158.49 ms | 63 MiB/s |
| b1_split/parse_only/serde_json_bytes/deeply_nested/1KB | 13.10 µs | 70 MiB/s |
| b1_split/parse_only/serde_json_bytes/deeply_nested/1MB | 15.35 ms | 65 MiB/s |
| b1_split/parse_only/serde_json_bytes/entity_heavy/100KB | 325.83 µs | 300 MiB/s |
| b1_split/parse_only/serde_json_bytes/entity_heavy/10KB | 32.54 µs | 312 MiB/s |
| b1_split/parse_only/serde_json_bytes/entity_heavy/10MB | 34.09 ms | 293 MiB/s |
| b1_split/parse_only/serde_json_bytes/entity_heavy/1KB | 3.34 µs | 320 MiB/s |
| b1_split/parse_only/serde_json_bytes/entity_heavy/1MB | 3.33 ms | 300 MiB/s |
| b1_split/parse_only/serde_json_bytes/list_heavy/100KB | 334.61 µs | 293 MiB/s |
| b1_split/parse_only/serde_json_bytes/list_heavy/10KB | 29.02 µs | 355 MiB/s |
| b1_split/parse_only/serde_json_bytes/list_heavy/10MB | 40.45 ms | 247 MiB/s |
| b1_split/parse_only/serde_json_bytes/list_heavy/1KB | 2.96 µs | 365 MiB/s |
| b1_split/parse_only/serde_json_bytes/list_heavy/1MB | 3.72 ms | 269 MiB/s |
| b1_split/parse_only/serde_json_bytes/number_heavy/100KB | 199.60 µs | 492 MiB/s |
| b1_split/parse_only/serde_json_bytes/number_heavy/10KB | 19.33 µs | 514 MiB/s |
| b1_split/parse_only/serde_json_bytes/number_heavy/10MB | 22.98 ms | 435 MiB/s |
| b1_split/parse_only/serde_json_bytes/number_heavy/1KB | 1.60 µs | 462 MiB/s |
| b1_split/parse_only/serde_json_bytes/number_heavy/1MB | 2.20 ms | 455 MiB/s |
| b1_split/parse_only/serde_json_bytes/string_escape_dense/100KB | 138.25 µs | 710 MiB/s |
| b1_split/parse_only/serde_json_bytes/string_escape_dense/10KB | 12.82 µs | 780 MiB/s |
| b1_split/parse_only/serde_json_bytes/string_escape_dense/10MB | 25.28 ms | 396 MiB/s |
| b1_split/parse_only/serde_json_bytes/string_escape_dense/1KB | 1.54 µs | 627 MiB/s |
| b1_split/parse_only/serde_json_bytes/string_escape_dense/1MB | 2.42 ms | 413 MiB/s |
| b1_split/parse_only/serde_json_bytes/string_escape_free/100KB | 24.88 µs | 3926 MiB/s |
| b1_split/parse_only/serde_json_bytes/string_escape_free/10KB | 2.78 µs | 3538 MiB/s |
| b1_split/parse_only/serde_json_bytes/string_escape_free/10MB | 3.93 ms | 2542 MiB/s |
| b1_split/parse_only/serde_json_bytes/string_escape_free/1KB | 476 ns | 2190 MiB/s |
| b1_split/parse_only/serde_json_bytes/string_escape_free/1MB | 305.76 µs | 3271 MiB/s |
| b1_split/parse_only/serde_json_bytes/wide_object/100KB | 443.45 µs | 224 MiB/s |
| b1_split/parse_only/serde_json_bytes/wide_object/10KB | 44.87 µs | 231 MiB/s |
| b1_split/parse_only/serde_json_bytes/wide_object/10MB | 45.81 ms | 218 MiB/s |
| b1_split/parse_only/serde_json_bytes/wide_object/1KB | 4.80 µs | 219 MiB/s |
| b1_split/parse_only/serde_json_bytes/wide_object/1MB | 4.51 ms | 223 MiB/s |
| b1_split/parse_only/simd_json/deeply_nested/100KB | 725.41 µs | 135 MiB/s |
| b1_split/parse_only/simd_json/deeply_nested/10KB | 75.86 µs | 131 MiB/s |
| b1_split/parse_only/simd_json/deeply_nested/10MB | 78.40 ms | 128 MiB/s |
| b1_split/parse_only/simd_json/deeply_nested/1KB | 7.13 µs | 129 MiB/s |
| b1_split/parse_only/simd_json/deeply_nested/1MB | 7.93 ms | 126 MiB/s |
| b1_split/parse_only/simd_json/entity_heavy/100KB | 174.95 µs | 559 MiB/s |
| b1_split/parse_only/simd_json/entity_heavy/10KB | 17.54 µs | 580 MiB/s |
| b1_split/parse_only/simd_json/entity_heavy/10MB | 20.52 ms | 487 MiB/s |
| b1_split/parse_only/simd_json/entity_heavy/1KB | 2.02 µs | 528 MiB/s |
| b1_split/parse_only/simd_json/entity_heavy/1MB | 1.78 ms | 562 MiB/s |
| b1_split/parse_only/simd_json/list_heavy/100KB | 185.44 µs | 528 MiB/s |
| b1_split/parse_only/simd_json/list_heavy/10KB | 16.87 µs | 611 MiB/s |
| b1_split/parse_only/simd_json/list_heavy/10MB | 28.04 ms | 357 MiB/s |
| b1_split/parse_only/simd_json/list_heavy/1KB | 2.05 µs | 527 MiB/s |
| b1_split/parse_only/simd_json/list_heavy/1MB | 2.45 ms | 409 MiB/s |
| b1_split/parse_only/simd_json/number_heavy/100KB | 163.50 µs | 601 MiB/s |
| b1_split/parse_only/simd_json/number_heavy/10KB | 15.48 µs | 641 MiB/s |
| b1_split/parse_only/simd_json/number_heavy/10MB | 21.24 ms | 471 MiB/s |
| b1_split/parse_only/simd_json/number_heavy/1KB | 1.48 µs | 499 MiB/s |
| b1_split/parse_only/simd_json/number_heavy/1MB | 1.85 ms | 541 MiB/s |
| b1_split/parse_only/simd_json/string_escape_dense/100KB | 81.27 µs | 1208 MiB/s |
| b1_split/parse_only/simd_json/string_escape_dense/10KB | 7.79 µs | 1284 MiB/s |
| b1_split/parse_only/simd_json/string_escape_dense/10MB | 12.25 ms | 817 MiB/s |
| b1_split/parse_only/simd_json/string_escape_dense/1KB | 1.07 µs | 908 MiB/s |
| b1_split/parse_only/simd_json/string_escape_dense/1MB | 932.29 µs | 1073 MiB/s |
| b1_split/parse_only/simd_json/string_escape_free/100KB | 33.26 µs | 2936 MiB/s |
| b1_split/parse_only/simd_json/string_escape_free/10KB | 3.26 µs | 3016 MiB/s |
| b1_split/parse_only/simd_json/string_escape_free/10MB | 4.53 ms | 2208 MiB/s |
| b1_split/parse_only/simd_json/string_escape_free/1KB | 630 ns | 1654 MiB/s |
| b1_split/parse_only/simd_json/string_escape_free/1MB | 397.04 µs | 2519 MiB/s |
| b1_split/parse_only/simd_json/wide_object/100KB | 219.96 µs | 451 MiB/s |
| b1_split/parse_only/simd_json/wide_object/10KB | 23.76 µs | 435 MiB/s |
| b1_split/parse_only/simd_json/wide_object/10MB | 31.67 ms | 316 MiB/s |
| b1_split/parse_only/simd_json/wide_object/1KB | 2.62 µs | 399 MiB/s |
| b1_split/parse_only/simd_json/wide_object/1MB | 2.94 ms | 341 MiB/s |
| b1_split/parse_only/sonic_rs/deeply_nested/100KB | 403.64 µs | 243 MiB/s |
| b1_split/parse_only/sonic_rs/deeply_nested/10KB | 40.28 µs | 246 MiB/s |
| b1_split/parse_only/sonic_rs/deeply_nested/10MB | 40.70 ms | 246 MiB/s |
| b1_split/parse_only/sonic_rs/deeply_nested/1KB | 3.60 µs | 255 MiB/s |
| b1_split/parse_only/sonic_rs/deeply_nested/1MB | 3.86 ms | 259 MiB/s |
| b1_split/parse_only/sonic_rs/entity_heavy/100KB | 75.24 µs | 1300 MiB/s |
| b1_split/parse_only/sonic_rs/entity_heavy/10KB | 7.32 µs | 1390 MiB/s |
| b1_split/parse_only/sonic_rs/entity_heavy/10MB | 7.70 ms | 1298 MiB/s |
| b1_split/parse_only/sonic_rs/entity_heavy/1KB | 799 ns | 1337 MiB/s |
| b1_split/parse_only/sonic_rs/entity_heavy/1MB | 770.61 µs | 1298 MiB/s |
| b1_split/parse_only/sonic_rs/list_heavy/100KB | 137.05 µs | 715 MiB/s |
| b1_split/parse_only/sonic_rs/list_heavy/10KB | 11.49 µs | 897 MiB/s |
| b1_split/parse_only/sonic_rs/list_heavy/10MB | 19.51 ms | 513 MiB/s |
| b1_split/parse_only/sonic_rs/list_heavy/1KB | 1.22 µs | 886 MiB/s |
| b1_split/parse_only/sonic_rs/list_heavy/1MB | 1.90 ms | 527 MiB/s |
| b1_split/parse_only/sonic_rs/number_heavy/100KB | 97.57 µs | 1007 MiB/s |
| b1_split/parse_only/sonic_rs/number_heavy/10KB | 9.17 µs | 1083 MiB/s |
| b1_split/parse_only/sonic_rs/number_heavy/10MB | 13.42 ms | 745 MiB/s |
| b1_split/parse_only/sonic_rs/number_heavy/1KB | 745 ns | 993 MiB/s |
| b1_split/parse_only/sonic_rs/number_heavy/1MB | 1.28 ms | 781 MiB/s |
| b1_split/parse_only/sonic_rs/string_escape_dense/100KB | 121.45 µs | 808 MiB/s |
| b1_split/parse_only/sonic_rs/string_escape_dense/10KB | 12.34 µs | 811 MiB/s |
| b1_split/parse_only/sonic_rs/string_escape_dense/10MB | 19.76 ms | 506 MiB/s |
| b1_split/parse_only/sonic_rs/string_escape_dense/1KB | 1.24 µs | 784 MiB/s |
| b1_split/parse_only/sonic_rs/string_escape_dense/1MB | 1.81 ms | 552 MiB/s |
| b1_split/parse_only/sonic_rs/string_escape_free/100KB | 10.86 µs | 8991 MiB/s |
| b1_split/parse_only/sonic_rs/string_escape_free/10KB | 1.35 µs | 7260 MiB/s |
| b1_split/parse_only/sonic_rs/string_escape_free/10MB | 1.53 ms | 6530 MiB/s |
| b1_split/parse_only/sonic_rs/string_escape_free/1KB | 225 ns | 4624 MiB/s |
| b1_split/parse_only/sonic_rs/string_escape_free/1MB | 119.17 µs | 8392 MiB/s |
| b1_split/parse_only/sonic_rs/wide_object/100KB | 116.17 µs | 855 MiB/s |
| b1_split/parse_only/sonic_rs/wide_object/10KB | 9.98 µs | 1037 MiB/s |
| b1_split/parse_only/sonic_rs/wide_object/10MB | 15.46 ms | 647 MiB/s |
| b1_split/parse_only/sonic_rs/wide_object/1KB | 1.12 µs | 939 MiB/s |
| b1_split/parse_only/sonic_rs/wide_object/1MB | 1.49 ms | 675 MiB/s |
| b1_split/serialize_only/apollo_json/deeply_nested/100KB | 286.27 µs | 342 MiB/s |
| b1_split/serialize_only/apollo_json/deeply_nested/10KB | 24.83 µs | 399 MiB/s |
| b1_split/serialize_only/apollo_json/deeply_nested/10MB | 32.68 ms | 306 MiB/s |
| b1_split/serialize_only/apollo_json/deeply_nested/1KB | 2.56 µs | 359 MiB/s |
| b1_split/serialize_only/apollo_json/deeply_nested/1MB | 3.23 ms | 309 MiB/s |
| b1_split/serialize_only/apollo_json/entity_heavy/100KB | 77.65 µs | 1259 MiB/s |
| b1_split/serialize_only/apollo_json/entity_heavy/10KB | 7.17 µs | 1418 MiB/s |
| b1_split/serialize_only/apollo_json/entity_heavy/10MB | 8.78 ms | 1139 MiB/s |
| b1_split/serialize_only/apollo_json/entity_heavy/1KB | 752 ns | 1420 MiB/s |
| b1_split/serialize_only/apollo_json/entity_heavy/1MB | 845.29 µs | 1183 MiB/s |
| b1_split/serialize_only/apollo_json/list_heavy/100KB | 112.89 µs | 868 MiB/s |
| b1_split/serialize_only/apollo_json/list_heavy/10KB | 10.55 µs | 977 MiB/s |
| b1_split/serialize_only/apollo_json/list_heavy/10MB | 32.29 ms | 310 MiB/s |
| b1_split/serialize_only/apollo_json/list_heavy/1KB | 1.17 µs | 927 MiB/s |
| b1_split/serialize_only/apollo_json/list_heavy/1MB | 2.99 ms | 335 MiB/s |
| b1_split/serialize_only/apollo_json/number_heavy/100KB | 74.51 µs | 1319 MiB/s |
| b1_split/serialize_only/apollo_json/number_heavy/10KB | 5.86 µs | 1694 MiB/s |
| b1_split/serialize_only/apollo_json/number_heavy/10MB | 15.60 ms | 641 MiB/s |
| b1_split/serialize_only/apollo_json/number_heavy/1KB | 542 ns | 1364 MiB/s |
| b1_split/serialize_only/apollo_json/number_heavy/1MB | 1.51 ms | 663 MiB/s |
| b1_split/serialize_only/apollo_json/string_escape_dense/100KB | 3.97 µs | 24697 MiB/s |
| b1_split/serialize_only/apollo_json/string_escape_dense/10KB | 435 ns | 23011 MiB/s |
| b1_split/serialize_only/apollo_json/string_escape_dense/10MB | 430.74 µs | 23217 MiB/s |
| b1_split/serialize_only/apollo_json/string_escape_dense/1KB | 107 ns | 9007 MiB/s |
| b1_split/serialize_only/apollo_json/string_escape_dense/1MB | 38.83 µs | 25756 MiB/s |
| b1_split/serialize_only/apollo_json/string_escape_free/100KB | 5.74 µs | 17012 MiB/s |
| b1_split/serialize_only/apollo_json/string_escape_free/10KB | 719 ns | 13682 MiB/s |
| b1_split/serialize_only/apollo_json/string_escape_free/10MB | 966.27 µs | 10349 MiB/s |
| b1_split/serialize_only/apollo_json/string_escape_free/1KB | 142 ns | 7330 MiB/s |
| b1_split/serialize_only/apollo_json/string_escape_free/1MB | 64.78 µs | 15437 MiB/s |
| b1_split/serialize_only/apollo_json/wide_object/100KB | 102.03 µs | 973 MiB/s |
| b1_split/serialize_only/apollo_json/wide_object/10KB | 9.09 µs | 1138 MiB/s |
| b1_split/serialize_only/apollo_json/wide_object/10MB | 13.15 ms | 760 MiB/s |
| b1_split/serialize_only/apollo_json/wide_object/1KB | 945 ns | 1109 MiB/s |
| b1_split/serialize_only/apollo_json/wide_object/1MB | 1.25 ms | 803 MiB/s |
| b1_split/serialize_only/serde_json_bytes/deeply_nested/100KB | 333.98 µs | 293 MiB/s |
| b1_split/serialize_only/serde_json_bytes/deeply_nested/10KB | 32.60 µs | 304 MiB/s |
| b1_split/serialize_only/serde_json_bytes/deeply_nested/10MB | 296.37 ms | 34 MiB/s |
| b1_split/serialize_only/serde_json_bytes/deeply_nested/1KB | 2.12 µs | 434 MiB/s |
| b1_split/serialize_only/serde_json_bytes/deeply_nested/1MB | 26.19 ms | 38 MiB/s |
| b1_split/serialize_only/serde_json_bytes/entity_heavy/100KB | 93.53 µs | 1045 MiB/s |
| b1_split/serialize_only/serde_json_bytes/entity_heavy/10KB | 9.56 µs | 1063 MiB/s |
| b1_split/serialize_only/serde_json_bytes/entity_heavy/10MB | 10.81 ms | 926 MiB/s |
| b1_split/serialize_only/serde_json_bytes/entity_heavy/1KB | 1.12 µs | 956 MiB/s |
| b1_split/serialize_only/serde_json_bytes/entity_heavy/1MB | 967.74 µs | 1034 MiB/s |
| b1_split/serialize_only/serde_json_bytes/list_heavy/100KB | 123.42 µs | 794 MiB/s |
| b1_split/serialize_only/serde_json_bytes/list_heavy/10KB | 11.42 µs | 902 MiB/s |
| b1_split/serialize_only/serde_json_bytes/list_heavy/10MB | 20.48 ms | 488 MiB/s |
| b1_split/serialize_only/serde_json_bytes/list_heavy/1KB | 1.35 µs | 805 MiB/s |
| b1_split/serialize_only/serde_json_bytes/list_heavy/1MB | 1.77 ms | 566 MiB/s |
| b1_split/serialize_only/serde_json_bytes/number_heavy/100KB | 116.67 µs | 842 MiB/s |
| b1_split/serialize_only/serde_json_bytes/number_heavy/10KB | 11.24 µs | 883 MiB/s |
| b1_split/serialize_only/serde_json_bytes/number_heavy/10MB | 17.25 ms | 580 MiB/s |
| b1_split/serialize_only/serde_json_bytes/number_heavy/1KB | 1.02 µs | 725 MiB/s |
| b1_split/serialize_only/serde_json_bytes/number_heavy/1MB | 1.48 ms | 677 MiB/s |
| b1_split/serialize_only/serde_json_bytes/string_escape_dense/100KB | 64.29 µs | 1527 MiB/s |
| b1_split/serialize_only/serde_json_bytes/string_escape_dense/10KB | 6.27 µs | 1595 MiB/s |
| b1_split/serialize_only/serde_json_bytes/string_escape_dense/10MB | 10.73 ms | 932 MiB/s |
| b1_split/serialize_only/serde_json_bytes/string_escape_dense/1KB | 683 ns | 1418 MiB/s |
| b1_split/serialize_only/serde_json_bytes/string_escape_dense/1MB | 948.89 µs | 1054 MiB/s |
| b1_split/serialize_only/serde_json_bytes/string_escape_free/100KB | 39.99 µs | 2442 MiB/s |
| b1_split/serialize_only/serde_json_bytes/string_escape_free/10KB | 4.44 µs | 2214 MiB/s |
| b1_split/serialize_only/serde_json_bytes/string_escape_free/10MB | 5.38 ms | 1857 MiB/s |
| b1_split/serialize_only/serde_json_bytes/string_escape_free/1KB | 633 ns | 1646 MiB/s |
| b1_split/serialize_only/serde_json_bytes/string_escape_free/1MB | 403.03 µs | 2481 MiB/s |
| b1_split/serialize_only/serde_json_bytes/wide_object/100KB | 127.87 µs | 776 MiB/s |
| b1_split/serialize_only/serde_json_bytes/wide_object/10KB | 12.09 µs | 856 MiB/s |
| b1_split/serialize_only/serde_json_bytes/wide_object/10MB | 15.90 ms | 629 MiB/s |
| b1_split/serialize_only/serde_json_bytes/wide_object/1KB | 1.30 µs | 806 MiB/s |
| b1_split/serialize_only/serde_json_bytes/wide_object/1MB | 1.42 ms | 707 MiB/s |
| b1_split/serialize_only/simd_json/deeply_nested/100KB | 246.57 µs | 397 MiB/s |
| b1_split/serialize_only/simd_json/deeply_nested/10KB | 28.88 µs | 343 MiB/s |
| b1_split/serialize_only/simd_json/deeply_nested/10MB | 32.16 ms | 311 MiB/s |
| b1_split/serialize_only/simd_json/deeply_nested/1KB | 2.15 µs | 426 MiB/s |
| b1_split/serialize_only/simd_json/deeply_nested/1MB | 2.62 ms | 381 MiB/s |
| b1_split/serialize_only/simd_json/entity_heavy/100KB | 102.90 µs | 950 MiB/s |
| b1_split/serialize_only/simd_json/entity_heavy/10KB | 10.08 µs | 1009 MiB/s |
| b1_split/serialize_only/simd_json/entity_heavy/10MB | 11.84 ms | 845 MiB/s |
| b1_split/serialize_only/simd_json/entity_heavy/1KB | 1.01 µs | 1060 MiB/s |
| b1_split/serialize_only/simd_json/entity_heavy/1MB | 1.07 ms | 935 MiB/s |
| b1_split/serialize_only/simd_json/list_heavy/100KB | 162.40 µs | 603 MiB/s |
| b1_split/serialize_only/simd_json/list_heavy/10KB | 14.74 µs | 699 MiB/s |
| b1_split/serialize_only/simd_json/list_heavy/10MB | 25.47 ms | 393 MiB/s |
| b1_split/serialize_only/simd_json/list_heavy/1KB | 1.57 µs | 689 MiB/s |
| b1_split/serialize_only/simd_json/list_heavy/1MB | 2.27 ms | 440 MiB/s |
| b1_split/serialize_only/simd_json/number_heavy/100KB | 113.33 µs | 867 MiB/s |
| b1_split/serialize_only/simd_json/number_heavy/10KB | 10.53 µs | 943 MiB/s |
| b1_split/serialize_only/simd_json/number_heavy/10MB | 18.91 ms | 529 MiB/s |
| b1_split/serialize_only/simd_json/number_heavy/1KB | 867 ns | 853 MiB/s |
| b1_split/serialize_only/simd_json/number_heavy/1MB | 1.65 ms | 607 MiB/s |
| b1_split/serialize_only/simd_json/string_escape_dense/100KB | 52.64 µs | 1865 MiB/s |
| b1_split/serialize_only/simd_json/string_escape_dense/10KB | 5.43 µs | 1843 MiB/s |
| b1_split/serialize_only/simd_json/string_escape_dense/10MB | 13.18 ms | 759 MiB/s |
| b1_split/serialize_only/simd_json/string_escape_dense/1KB | 530 ns | 1826 MiB/s |
| b1_split/serialize_only/simd_json/string_escape_dense/1MB | 945.46 µs | 1058 MiB/s |
| b1_split/serialize_only/simd_json/string_escape_free/100KB | 15.70 µs | 6221 MiB/s |
| b1_split/serialize_only/simd_json/string_escape_free/10KB | 1.78 µs | 5521 MiB/s |
| b1_split/serialize_only/simd_json/string_escape_free/10MB | 3.52 ms | 2842 MiB/s |
| b1_split/serialize_only/simd_json/string_escape_free/1KB | 208 ns | 5003 MiB/s |
| b1_split/serialize_only/simd_json/string_escape_free/1MB | 176.95 µs | 5652 MiB/s |
| b1_split/serialize_only/simd_json/wide_object/100KB | 161.53 µs | 615 MiB/s |
| b1_split/serialize_only/simd_json/wide_object/10KB | 15.11 µs | 685 MiB/s |
| b1_split/serialize_only/simd_json/wide_object/10MB | 22.42 ms | 446 MiB/s |
| b1_split/serialize_only/simd_json/wide_object/1KB | 1.45 µs | 725 MiB/s |
| b1_split/serialize_only/simd_json/wide_object/1MB | 1.93 ms | 521 MiB/s |
| b1_split/serialize_only/sonic_rs/deeply_nested/100KB | 340.92 µs | 287 MiB/s |
| b1_split/serialize_only/sonic_rs/deeply_nested/10KB | 34.59 µs | 286 MiB/s |
| b1_split/serialize_only/sonic_rs/deeply_nested/10MB | 39.96 ms | 250 MiB/s |
| b1_split/serialize_only/sonic_rs/deeply_nested/1KB | 3.30 µs | 279 MiB/s |
| b1_split/serialize_only/sonic_rs/deeply_nested/1MB | 3.47 ms | 288 MiB/s |
| b1_split/serialize_only/sonic_rs/entity_heavy/100KB | 89.10 µs | 1097 MiB/s |
| b1_split/serialize_only/sonic_rs/entity_heavy/10KB | 9.50 µs | 1070 MiB/s |
| b1_split/serialize_only/sonic_rs/entity_heavy/10MB | 10.05 ms | 995 MiB/s |
| b1_split/serialize_only/sonic_rs/entity_heavy/1KB | 1.07 µs | 997 MiB/s |
| b1_split/serialize_only/sonic_rs/entity_heavy/1MB | 898.57 µs | 1113 MiB/s |
| b1_split/serialize_only/sonic_rs/list_heavy/100KB | 168.38 µs | 582 MiB/s |
| b1_split/serialize_only/sonic_rs/list_heavy/10KB | 15.23 µs | 677 MiB/s |
| b1_split/serialize_only/sonic_rs/list_heavy/10MB | 20.16 ms | 496 MiB/s |
| b1_split/serialize_only/sonic_rs/list_heavy/1KB | 1.51 µs | 716 MiB/s |
| b1_split/serialize_only/sonic_rs/list_heavy/1MB | 1.87 ms | 536 MiB/s |
| b1_split/serialize_only/sonic_rs/number_heavy/100KB | 134.43 µs | 731 MiB/s |
| b1_split/serialize_only/sonic_rs/number_heavy/10KB | 12.54 µs | 792 MiB/s |
| b1_split/serialize_only/sonic_rs/number_heavy/10MB | 17.07 ms | 586 MiB/s |
| b1_split/serialize_only/sonic_rs/number_heavy/1KB | 1.01 µs | 728 MiB/s |
| b1_split/serialize_only/sonic_rs/number_heavy/1MB | 1.57 ms | 635 MiB/s |
| b1_split/serialize_only/sonic_rs/string_escape_dense/100KB | 39.29 µs | 2498 MiB/s |
| b1_split/serialize_only/sonic_rs/string_escape_dense/10KB | 4.25 µs | 2355 MiB/s |
| b1_split/serialize_only/sonic_rs/string_escape_dense/10MB | 6.51 ms | 1537 MiB/s |
| b1_split/serialize_only/sonic_rs/string_escape_dense/1KB | 445 ns | 2176 MiB/s |
| b1_split/serialize_only/sonic_rs/string_escape_dense/1MB | 426.35 µs | 2346 MiB/s |
| b1_split/serialize_only/sonic_rs/string_escape_free/100KB | 9.91 µs | 9860 MiB/s |
| b1_split/serialize_only/sonic_rs/string_escape_free/10KB | 1.32 µs | 7477 MiB/s |
| b1_split/serialize_only/sonic_rs/string_escape_free/10MB | 2.12 ms | 4728 MiB/s |
| b1_split/serialize_only/sonic_rs/string_escape_free/1KB | 275 ns | 3797 MiB/s |
| b1_split/serialize_only/sonic_rs/string_escape_free/1MB | 107.20 µs | 9329 MiB/s |
| b1_split/serialize_only/sonic_rs/wide_object/100KB | 153.97 µs | 645 MiB/s |
| b1_split/serialize_only/sonic_rs/wide_object/10KB | 16.01 µs | 646 MiB/s |
| b1_split/serialize_only/sonic_rs/wide_object/10MB | 16.68 ms | 600 MiB/s |
| b1_split/serialize_only/sonic_rs/wide_object/1KB | 1.64 µs | 638 MiB/s |
| b1_split/serialize_only/sonic_rs/wide_object/1MB | 1.57 ms | 640 MiB/s |
| b2_merge/disjoint_siblings/apollo_json/100KB | 993 ns | 98520 MiB/s |
| b2_merge/disjoint_siblings/apollo_json/10KB | 941 ns | 10616 MiB/s |
| b2_merge/disjoint_siblings/apollo_json/10MB | 967 ns | 10336148 MiB/s |
| b2_merge/disjoint_siblings/apollo_json/1KB | 927 ns | 1268 MiB/s |
| b2_merge/disjoint_siblings/apollo_json/1MB | 983 ns | 1017037 MiB/s |
| b2_merge/disjoint_siblings/serde_json_bytes/100KB | 1.12 µs | 87421 MiB/s |
| b2_merge/disjoint_siblings/serde_json_bytes/10KB | 929 ns | 10749 MiB/s |
| b2_merge/disjoint_siblings/serde_json_bytes/10MB | 7.73 µs | 1293536 MiB/s |
| b2_merge/disjoint_siblings/serde_json_bytes/1KB | 815 ns | 1443 MiB/s |
| b2_merge/disjoint_siblings/serde_json_bytes/1MB | 3.04 µs | 329088 MiB/s |
| b2_merge/disjoint_siblings/simd_json/100KB | 1.06 µs | 92615 MiB/s |
| b2_merge/disjoint_siblings/simd_json/10KB | 858 ns | 11642 MiB/s |
| b2_merge/disjoint_siblings/simd_json/10MB | 6.08 µs | 1643879 MiB/s |
| b2_merge/disjoint_siblings/simd_json/1KB | 751 ns | 1565 MiB/s |
| b2_merge/disjoint_siblings/simd_json/1MB | 2.31 µs | 432991 MiB/s |
| b2_merge/disjoint_siblings/sonic_rs/100KB | 1.91 µs | 51199 MiB/s |
| b2_merge/disjoint_siblings/sonic_rs/10KB | 1.91 µs | 5220 MiB/s |
| b2_merge/disjoint_siblings/sonic_rs/10MB | 1.90 µs | 5257833 MiB/s |
| b2_merge/disjoint_siblings/sonic_rs/1KB | 1.90 µs | 619 MiB/s |
| b2_merge/disjoint_siblings/sonic_rs/1MB | 1.90 µs | 525351 MiB/s |
| b2_merge/overlapping_entities/apollo_json/100KB | 209.62 µs | 421 MiB/s |
| b2_merge/overlapping_entities/apollo_json/10KB | 23.58 µs | 381 MiB/s |
| b2_merge/overlapping_entities/apollo_json/10MB | 21.83 ms | 413 MiB/s |
| b2_merge/overlapping_entities/apollo_json/1KB | 4.01 µs | 320 MiB/s |
| b2_merge/overlapping_entities/apollo_json/1MB | 2.08 ms | 433 MiB/s |
| b2_merge/overlapping_entities/serde_json_bytes/100KB | 181.22 µs | 487 MiB/s |
| b2_merge/overlapping_entities/serde_json_bytes/10KB | 17.84 µs | 504 MiB/s |
| b2_merge/overlapping_entities/serde_json_bytes/10MB | 29.48 ms | 306 MiB/s |
| b2_merge/overlapping_entities/serde_json_bytes/1KB | 2.67 µs | 480 MiB/s |
| b2_merge/overlapping_entities/serde_json_bytes/1MB | 2.11 ms | 427 MiB/s |
| b2_merge/overlapping_entities/simd_json/100KB | 208.88 µs | 422 MiB/s |
| b2_merge/overlapping_entities/simd_json/10KB | 21.30 µs | 422 MiB/s |
| b2_merge/overlapping_entities/simd_json/10MB | 23.73 ms | 380 MiB/s |
| b2_merge/overlapping_entities/simd_json/1KB | 3.17 µs | 403 MiB/s |
| b2_merge/overlapping_entities/simd_json/1MB | 2.18 ms | 412 MiB/s |
| b2_merge/overlapping_entities/sonic_rs/100KB | 499.45 µs | 177 MiB/s |
| b2_merge/overlapping_entities/sonic_rs/10KB | 51.24 µs | 175 MiB/s |
| b2_merge/overlapping_entities/sonic_rs/10MB | 63.16 ms | 143 MiB/s |
| b2_merge/overlapping_entities/sonic_rs/1KB | 8.18 µs | 156 MiB/s |
| b2_merge/overlapping_entities/sonic_rs/1MB | 5.20 ms | 173 MiB/s |
| b2_merge/repeated_subtree/apollo_json/100KB | 127.30 µs | 802 MiB/s |
| b2_merge/repeated_subtree/apollo_json/10KB | 16.77 µs | 677 MiB/s |
| b2_merge/repeated_subtree/apollo_json/10MB | 12.85 ms | 779 MiB/s |
| b2_merge/repeated_subtree/apollo_json/1KB | 2.61 µs | 480 MiB/s |
| b2_merge/repeated_subtree/apollo_json/1MB | 1.19 ms | 841 MiB/s |
| b2_merge/repeated_subtree/serde_json_bytes/100KB | 150.30 µs | 679 MiB/s |
| b2_merge/repeated_subtree/serde_json_bytes/10KB | 17.63 µs | 644 MiB/s |
| b2_merge/repeated_subtree/serde_json_bytes/10MB | 16.52 ms | 606 MiB/s |
| b2_merge/repeated_subtree/serde_json_bytes/1KB | 2.21 µs | 567 MiB/s |
| b2_merge/repeated_subtree/serde_json_bytes/1MB | 1.64 ms | 613 MiB/s |
| b2_merge/repeated_subtree/simd_json/100KB | 199.45 µs | 512 MiB/s |
| b2_merge/repeated_subtree/simd_json/10KB | 21.12 µs | 538 MiB/s |
| b2_merge/repeated_subtree/simd_json/10MB | 20.58 ms | 486 MiB/s |
| b2_merge/repeated_subtree/simd_json/1KB | 2.48 µs | 504 MiB/s |
| b2_merge/repeated_subtree/simd_json/1MB | 2.02 ms | 498 MiB/s |
| b2_merge/repeated_subtree/sonic_rs/100KB | 428.31 µs | 238 MiB/s |
| b2_merge/repeated_subtree/sonic_rs/10KB | 51.77 µs | 219 MiB/s |
| b2_merge/repeated_subtree/sonic_rs/10MB | 43.85 ms | 228 MiB/s |
| b2_merge/repeated_subtree/sonic_rs/1KB | 6.90 µs | 181 MiB/s |
| b2_merge/repeated_subtree/sonic_rs/1MB | 4.32 ms | 233 MiB/s |
| b3_sparse_access/read_modify/apollo_json/deeply_nested/100KB | 35.55 µs | - |
| b3_sparse_access/read_modify/apollo_json/deeply_nested/10KB | 33.08 µs | - |
| b3_sparse_access/read_modify/apollo_json/deeply_nested/10MB | 95.84 µs | - |
| b3_sparse_access/read_modify/apollo_json/deeply_nested/1KB | 13.65 µs | - |
| b3_sparse_access/read_modify/apollo_json/deeply_nested/1MB | 43.18 µs | - |
| b3_sparse_access/read_modify/apollo_json/entity_heavy/100KB | 3.49 µs | - |
| b3_sparse_access/read_modify/apollo_json/entity_heavy/10KB | 2.53 µs | - |
| b3_sparse_access/read_modify/apollo_json/entity_heavy/10MB | 78.63 µs | - |
| b3_sparse_access/read_modify/apollo_json/entity_heavy/1KB | 2.48 µs | - |
| b3_sparse_access/read_modify/apollo_json/entity_heavy/1MB | 11.43 µs | - |
| b3_sparse_access/read_modify/apollo_json/list_heavy/100KB | 2.90 µs | - |
| b3_sparse_access/read_modify/apollo_json/list_heavy/10KB | 2.13 µs | - |
| b3_sparse_access/read_modify/apollo_json/list_heavy/10MB | 50.32 µs | - |
| b3_sparse_access/read_modify/apollo_json/list_heavy/1KB | 1.96 µs | - |
| b3_sparse_access/read_modify/apollo_json/list_heavy/1MB | 7.58 µs | - |
| b3_sparse_access/read_modify/apollo_json/number_heavy/100KB | 2.50 µs | - |
| b3_sparse_access/read_modify/apollo_json/number_heavy/10KB | 1.81 µs | - |
| b3_sparse_access/read_modify/apollo_json/number_heavy/10MB | 51.95 µs | - |
| b3_sparse_access/read_modify/apollo_json/number_heavy/1KB | 1.79 µs | - |
| b3_sparse_access/read_modify/apollo_json/number_heavy/1MB | 7.47 µs | - |
| b3_sparse_access/read_modify/apollo_json/string_escape_dense/100KB | 5.96 µs | - |
| b3_sparse_access/read_modify/apollo_json/string_escape_dense/10KB | 4.47 µs | - |
| b3_sparse_access/read_modify/apollo_json/string_escape_dense/10MB | 65.88 µs | - |
| b3_sparse_access/read_modify/apollo_json/string_escape_dense/1KB | 1.98 µs | - |
| b3_sparse_access/read_modify/apollo_json/string_escape_dense/1MB | 12.21 µs | - |
| b3_sparse_access/read_modify/apollo_json/string_escape_free/100KB | 3.80 µs | - |
| b3_sparse_access/read_modify/apollo_json/string_escape_free/10KB | 1.91 µs | - |
| b3_sparse_access/read_modify/apollo_json/string_escape_free/10MB | 186.67 µs | - |
| b3_sparse_access/read_modify/apollo_json/string_escape_free/1KB | 1.50 µs | - |
| b3_sparse_access/read_modify/apollo_json/string_escape_free/1MB | 21.48 µs | - |
| b3_sparse_access/read_modify/apollo_json/wide_object/100KB | 7.98 µs | - |
| b3_sparse_access/read_modify/apollo_json/wide_object/10KB | 8.08 µs | - |
| b3_sparse_access/read_modify/apollo_json/wide_object/10MB | 13.69 µs | - |
| b3_sparse_access/read_modify/apollo_json/wide_object/1KB | 2.37 µs | - |
| b3_sparse_access/read_modify/apollo_json/wide_object/1MB | 8.56 µs | - |
| b3_sparse_access/read_modify/serde_json_bytes/deeply_nested/100KB | 7.75 µs | - |
| b3_sparse_access/read_modify/serde_json_bytes/deeply_nested/10KB | 6.51 µs | - |
| b3_sparse_access/read_modify/serde_json_bytes/deeply_nested/10MB | 25.38 µs | - |
| b3_sparse_access/read_modify/serde_json_bytes/deeply_nested/1KB | 2.25 µs | - |
| b3_sparse_access/read_modify/serde_json_bytes/deeply_nested/1MB | 24.22 µs | - |
| b3_sparse_access/read_modify/serde_json_bytes/entity_heavy/100KB | 623 ns | - |
| b3_sparse_access/read_modify/serde_json_bytes/entity_heavy/10KB | 546 ns | - |
| b3_sparse_access/read_modify/serde_json_bytes/entity_heavy/10MB | 4.10 µs | - |
| b3_sparse_access/read_modify/serde_json_bytes/entity_heavy/1KB | 509 ns | - |
| b3_sparse_access/read_modify/serde_json_bytes/entity_heavy/1MB | 1.34 µs | - |
| b3_sparse_access/read_modify/serde_json_bytes/list_heavy/100KB | 440 ns | - |
| b3_sparse_access/read_modify/serde_json_bytes/list_heavy/10KB | 369 ns | - |
| b3_sparse_access/read_modify/serde_json_bytes/list_heavy/10MB | 2.97 µs | - |
| b3_sparse_access/read_modify/serde_json_bytes/list_heavy/1KB | 316 ns | - |
| b3_sparse_access/read_modify/serde_json_bytes/list_heavy/1MB | 1.03 µs | - |
| b3_sparse_access/read_modify/serde_json_bytes/number_heavy/100KB | 390 ns | - |
| b3_sparse_access/read_modify/serde_json_bytes/number_heavy/10KB | 402 ns | - |
| b3_sparse_access/read_modify/serde_json_bytes/number_heavy/10MB | 1.90 µs | - |
| b3_sparse_access/read_modify/serde_json_bytes/number_heavy/1KB | 339 ns | - |
| b3_sparse_access/read_modify/serde_json_bytes/number_heavy/1MB | 450 ns | - |
| b3_sparse_access/read_modify/serde_json_bytes/string_escape_dense/100KB | 380 ns | - |
| b3_sparse_access/read_modify/serde_json_bytes/string_escape_dense/10KB | 350 ns | - |
| b3_sparse_access/read_modify/serde_json_bytes/string_escape_dense/10MB | 460 ns | - |
| b3_sparse_access/read_modify/serde_json_bytes/string_escape_dense/1KB | 140 ns | - |
| b3_sparse_access/read_modify/serde_json_bytes/string_escape_dense/1MB | 391 ns | - |
| b3_sparse_access/read_modify/serde_json_bytes/string_escape_free/100KB | 311 ns | - |
| b3_sparse_access/read_modify/serde_json_bytes/string_escape_free/10KB | 317 ns | - |
| b3_sparse_access/read_modify/serde_json_bytes/string_escape_free/10MB | 365 ns | - |
| b3_sparse_access/read_modify/serde_json_bytes/string_escape_free/1KB | 295 ns | - |
| b3_sparse_access/read_modify/serde_json_bytes/string_escape_free/1MB | 342 ns | - |
| b3_sparse_access/read_modify/serde_json_bytes/wide_object/100KB | 462 ns | - |
| b3_sparse_access/read_modify/serde_json_bytes/wide_object/10KB | 405 ns | - |
| b3_sparse_access/read_modify/serde_json_bytes/wide_object/10MB | 2.23 µs | - |
| b3_sparse_access/read_modify/serde_json_bytes/wide_object/1KB | 378 ns | - |
| b3_sparse_access/read_modify/serde_json_bytes/wide_object/1MB | 620 ns | - |
| b3_sparse_access/read_modify/simd_json/deeply_nested/100KB | 4.73 µs | - |
| b3_sparse_access/read_modify/simd_json/deeply_nested/10KB | 5.45 µs | - |
| b3_sparse_access/read_modify/simd_json/deeply_nested/10MB | 8.50 µs | - |
| b3_sparse_access/read_modify/simd_json/deeply_nested/1KB | 1.83 µs | - |
| b3_sparse_access/read_modify/simd_json/deeply_nested/1MB | 6.31 µs | - |
| b3_sparse_access/read_modify/simd_json/entity_heavy/100KB | 633 ns | - |
| b3_sparse_access/read_modify/simd_json/entity_heavy/10KB | 550 ns | - |
| b3_sparse_access/read_modify/simd_json/entity_heavy/10MB | 3.88 µs | - |
| b3_sparse_access/read_modify/simd_json/entity_heavy/1KB | 505 ns | - |
| b3_sparse_access/read_modify/simd_json/entity_heavy/1MB | 1.52 µs | - |
| b3_sparse_access/read_modify/simd_json/list_heavy/100KB | 463 ns | - |
| b3_sparse_access/read_modify/simd_json/list_heavy/10KB | 404 ns | - |
| b3_sparse_access/read_modify/simd_json/list_heavy/10MB | 2.64 µs | - |
| b3_sparse_access/read_modify/simd_json/list_heavy/1KB | 365 ns | - |
| b3_sparse_access/read_modify/simd_json/list_heavy/1MB | 601 ns | - |
| b3_sparse_access/read_modify/simd_json/number_heavy/100KB | 407 ns | - |
| b3_sparse_access/read_modify/simd_json/number_heavy/10KB | 381 ns | - |
| b3_sparse_access/read_modify/simd_json/number_heavy/10MB | 1.16 µs | - |
| b3_sparse_access/read_modify/simd_json/number_heavy/1KB | 376 ns | - |
| b3_sparse_access/read_modify/simd_json/number_heavy/1MB | 495 ns | - |
| b3_sparse_access/read_modify/simd_json/string_escape_dense/100KB | 420 ns | - |
| b3_sparse_access/read_modify/simd_json/string_escape_dense/10KB | 372 ns | - |
| b3_sparse_access/read_modify/simd_json/string_escape_dense/10MB | 702 ns | - |
| b3_sparse_access/read_modify/simd_json/string_escape_dense/1KB | 143 ns | - |
| b3_sparse_access/read_modify/simd_json/string_escape_dense/1MB | 488 ns | - |
| b3_sparse_access/read_modify/simd_json/string_escape_free/100KB | 343 ns | - |
| b3_sparse_access/read_modify/simd_json/string_escape_free/10KB | 331 ns | - |
| b3_sparse_access/read_modify/simd_json/string_escape_free/10MB | 575 ns | - |
| b3_sparse_access/read_modify/simd_json/string_escape_free/1KB | 315 ns | - |
| b3_sparse_access/read_modify/simd_json/string_escape_free/1MB | 388 ns | - |
| b3_sparse_access/read_modify/simd_json/wide_object/100KB | 520 ns | - |
| b3_sparse_access/read_modify/simd_json/wide_object/10KB | 457 ns | - |
| b3_sparse_access/read_modify/simd_json/wide_object/10MB | 2.16 µs | - |
| b3_sparse_access/read_modify/simd_json/wide_object/1KB | 389 ns | - |
| b3_sparse_access/read_modify/simd_json/wide_object/1MB | 585 ns | - |
| b3_sparse_access/read_modify/sonic_rs/deeply_nested/100KB | 32.30 µs | - |
| b3_sparse_access/read_modify/sonic_rs/deeply_nested/10KB | 31.96 µs | - |
| b3_sparse_access/read_modify/sonic_rs/deeply_nested/10MB | 127.26 µs | - |
| b3_sparse_access/read_modify/sonic_rs/deeply_nested/1KB | 12.78 µs | - |
| b3_sparse_access/read_modify/sonic_rs/deeply_nested/1MB | 40.97 µs | - |
| b3_sparse_access/read_modify/sonic_rs/entity_heavy/100KB | 2.49 µs | - |
| b3_sparse_access/read_modify/sonic_rs/entity_heavy/10KB | 1.41 µs | - |
| b3_sparse_access/read_modify/sonic_rs/entity_heavy/10MB | 124.09 µs | - |
| b3_sparse_access/read_modify/sonic_rs/entity_heavy/1KB | 1.25 µs | - |
| b3_sparse_access/read_modify/sonic_rs/entity_heavy/1MB | 13.86 µs | - |
| b3_sparse_access/read_modify/sonic_rs/list_heavy/100KB | 2.12 µs | - |
| b3_sparse_access/read_modify/sonic_rs/list_heavy/10KB | 1.20 µs | - |
| b3_sparse_access/read_modify/sonic_rs/list_heavy/10MB | 86.20 µs | - |
| b3_sparse_access/read_modify/sonic_rs/list_heavy/1KB | 985 ns | - |
| b3_sparse_access/read_modify/sonic_rs/list_heavy/1MB | 10.19 µs | - |
| b3_sparse_access/read_modify/sonic_rs/number_heavy/100KB | 1.79 µs | - |
| b3_sparse_access/read_modify/sonic_rs/number_heavy/10KB | 1.02 µs | - |
| b3_sparse_access/read_modify/sonic_rs/number_heavy/10MB | 84.11 µs | - |
| b3_sparse_access/read_modify/sonic_rs/number_heavy/1KB | 860 ns | - |
| b3_sparse_access/read_modify/sonic_rs/number_heavy/1MB | 9.29 µs | - |
| b3_sparse_access/read_modify/sonic_rs/string_escape_dense/100KB | 1.70 µs | - |
| b3_sparse_access/read_modify/sonic_rs/string_escape_dense/10KB | 805 ns | - |
| b3_sparse_access/read_modify/sonic_rs/string_escape_dense/10MB | 99.18 µs | - |
| b3_sparse_access/read_modify/sonic_rs/string_escape_dense/1KB | 336 ns | - |
| b3_sparse_access/read_modify/sonic_rs/string_escape_dense/1MB | 10.50 µs | - |
| b3_sparse_access/read_modify/sonic_rs/string_escape_free/100KB | 3.78 µs | - |
| b3_sparse_access/read_modify/sonic_rs/string_escape_free/10KB | 998 ns | - |
| b3_sparse_access/read_modify/sonic_rs/string_escape_free/10MB | 316.28 µs | - |
| b3_sparse_access/read_modify/sonic_rs/string_escape_free/1KB | 617 ns | - |
| b3_sparse_access/read_modify/sonic_rs/string_escape_free/1MB | 32.64 µs | - |
| b3_sparse_access/read_modify/sonic_rs/wide_object/100KB | 8.55 µs | - |
| b3_sparse_access/read_modify/sonic_rs/wide_object/10KB | 8.34 µs | - |
| b3_sparse_access/read_modify/sonic_rs/wide_object/10MB | 16.98 µs | - |
| b3_sparse_access/read_modify/sonic_rs/wide_object/1KB | 1.49 µs | - |
| b3_sparse_access/read_modify/sonic_rs/wide_object/1MB | 9.44 µs | - |
| b4_convert/from_legacy/apollo_json/deeply_nested/100KB | 1.26 ms | 78 MiB/s |
| b4_convert/from_legacy/apollo_json/deeply_nested/10KB | 125.71 µs | 79 MiB/s |
| b4_convert/from_legacy/apollo_json/deeply_nested/10MB | 378.78 ms | 26 MiB/s |
| b4_convert/from_legacy/apollo_json/deeply_nested/1KB | 10.18 µs | 90 MiB/s |
| b4_convert/from_legacy/apollo_json/deeply_nested/1MB | 37.98 ms | 26 MiB/s |
| b4_convert/from_legacy/apollo_json/entity_heavy/100KB | 321.25 µs | 304 MiB/s |
| b4_convert/from_legacy/apollo_json/entity_heavy/10KB | 31.29 µs | 325 MiB/s |
| b4_convert/from_legacy/apollo_json/entity_heavy/10MB | 33.50 ms | 298 MiB/s |
| b4_convert/from_legacy/apollo_json/entity_heavy/1KB | 3.49 µs | 306 MiB/s |
| b4_convert/from_legacy/apollo_json/entity_heavy/1MB | 3.34 ms | 300 MiB/s |
| b4_convert/from_legacy/apollo_json/list_heavy/100KB | 542.99 µs | 180 MiB/s |
| b4_convert/from_legacy/apollo_json/list_heavy/10KB | 50.09 µs | 206 MiB/s |
| b4_convert/from_legacy/apollo_json/list_heavy/10MB | 63.02 ms | 159 MiB/s |
| b4_convert/from_legacy/apollo_json/list_heavy/1KB | 5.81 µs | 186 MiB/s |
| b4_convert/from_legacy/apollo_json/list_heavy/1MB | 6.26 ms | 160 MiB/s |
| b4_convert/from_legacy/apollo_json/number_heavy/100KB | 424.40 µs | 231 MiB/s |
| b4_convert/from_legacy/apollo_json/number_heavy/10KB | 41.88 µs | 237 MiB/s |
| b4_convert/from_legacy/apollo_json/number_heavy/10MB | 46.92 ms | 213 MiB/s |
| b4_convert/from_legacy/apollo_json/number_heavy/1KB | 3.81 µs | 194 MiB/s |
| b4_convert/from_legacy/apollo_json/number_heavy/1MB | 4.56 ms | 219 MiB/s |
| b4_convert/from_legacy/apollo_json/string_escape_dense/100KB | 9.24 µs | 10627 MiB/s |
| b4_convert/from_legacy/apollo_json/string_escape_dense/10KB | 1.25 µs | 7995 MiB/s |
| b4_convert/from_legacy/apollo_json/string_escape_dense/10MB | 1.16 ms | 8656 MiB/s |
| b4_convert/from_legacy/apollo_json/string_escape_dense/1KB | 317 ns | 3056 MiB/s |
| b4_convert/from_legacy/apollo_json/string_escape_dense/1MB | 105.44 µs | 9485 MiB/s |
| b4_convert/from_legacy/apollo_json/string_escape_free/100KB | 23.73 µs | 4116 MiB/s |
| b4_convert/from_legacy/apollo_json/string_escape_free/10KB | 2.57 µs | 3826 MiB/s |
| b4_convert/from_legacy/apollo_json/string_escape_free/10MB | 2.70 ms | 3698 MiB/s |
| b4_convert/from_legacy/apollo_json/string_escape_free/1KB | 554 ns | 1883 MiB/s |
| b4_convert/from_legacy/apollo_json/string_escape_free/1MB | 262.33 µs | 3812 MiB/s |
| b4_convert/from_legacy/apollo_json/wide_object/100KB | 448.20 µs | 222 MiB/s |
| b4_convert/from_legacy/apollo_json/wide_object/10KB | 46.26 µs | 224 MiB/s |
| b4_convert/from_legacy/apollo_json/wide_object/10MB | 48.91 ms | 204 MiB/s |
| b4_convert/from_legacy/apollo_json/wide_object/1KB | 5.00 µs | 209 MiB/s |
| b4_convert/from_legacy/apollo_json/wide_object/1MB | 4.72 ms | 213 MiB/s |
| b4_convert/from_legacy/serde_json_bytes/deeply_nested/100KB | 1.66 ms | 59 MiB/s |
| b4_convert/from_legacy/serde_json_bytes/deeply_nested/10KB | 136.46 µs | 73 MiB/s |
| b4_convert/from_legacy/serde_json_bytes/deeply_nested/10MB | 413.46 ms | 24 MiB/s |
| b4_convert/from_legacy/serde_json_bytes/deeply_nested/1KB | 11.80 µs | 78 MiB/s |
| b4_convert/from_legacy/serde_json_bytes/deeply_nested/1MB | 41.85 ms | 24 MiB/s |
| b4_convert/from_legacy/serde_json_bytes/entity_heavy/100KB | 108.00 µs | 905 MiB/s |
| b4_convert/from_legacy/serde_json_bytes/entity_heavy/10KB | 10.29 µs | 988 MiB/s |
| b4_convert/from_legacy/serde_json_bytes/entity_heavy/10MB | 13.11 ms | 763 MiB/s |
| b4_convert/from_legacy/serde_json_bytes/entity_heavy/1KB | 1.09 µs | 980 MiB/s |
| b4_convert/from_legacy/serde_json_bytes/entity_heavy/1MB | 1.18 ms | 850 MiB/s |
| b4_convert/from_legacy/serde_json_bytes/list_heavy/100KB | 69.57 µs | 1409 MiB/s |
| b4_convert/from_legacy/serde_json_bytes/list_heavy/10KB | 7.52 µs | 1371 MiB/s |
| b4_convert/from_legacy/serde_json_bytes/list_heavy/10MB | 14.23 ms | 703 MiB/s |
| b4_convert/from_legacy/serde_json_bytes/list_heavy/1KB | 803 ns | 1347 MiB/s |
| b4_convert/from_legacy/serde_json_bytes/list_heavy/1MB | 1.20 ms | 835 MiB/s |
| b4_convert/from_legacy/serde_json_bytes/number_heavy/100KB | 31.99 µs | 3072 MiB/s |
| b4_convert/from_legacy/serde_json_bytes/number_heavy/10KB | 2.98 µs | 3335 MiB/s |
| b4_convert/from_legacy/serde_json_bytes/number_heavy/10MB | 6.81 ms | 1468 MiB/s |
| b4_convert/from_legacy/serde_json_bytes/number_heavy/1KB | 351 ns | 2103 MiB/s |
| b4_convert/from_legacy/serde_json_bytes/number_heavy/1MB | 381.37 µs | 2622 MiB/s |
| b4_convert/from_legacy/serde_json_bytes/string_escape_dense/100KB | 1.31 µs | 74819 MiB/s |
| b4_convert/from_legacy/serde_json_bytes/string_escape_dense/10KB | 252 ns | 39690 MiB/s |
| b4_convert/from_legacy/serde_json_bytes/string_escape_dense/10MB | 134.38 µs | 74419 MiB/s |
| b4_convert/from_legacy/serde_json_bytes/string_escape_dense/1KB | 143 ns | 6780 MiB/s |
| b4_convert/from_legacy/serde_json_bytes/string_escape_dense/1MB | 13.57 µs | 73719 MiB/s |
| b4_convert/from_legacy/serde_json_bytes/string_escape_free/100KB | 4.04 µs | 24166 MiB/s |
| b4_convert/from_legacy/serde_json_bytes/string_escape_free/10KB | 521 ns | 18872 MiB/s |
| b4_convert/from_legacy/serde_json_bytes/string_escape_free/10MB | 421.53 µs | 23723 MiB/s |
| b4_convert/from_legacy/serde_json_bytes/string_escape_free/1KB | 185 ns | 5630 MiB/s |
| b4_convert/from_legacy/serde_json_bytes/string_escape_free/1MB | 43.49 µs | 22995 MiB/s |
| b4_convert/from_legacy/serde_json_bytes/wide_object/100KB | 85.60 µs | 1160 MiB/s |
| b4_convert/from_legacy/serde_json_bytes/wide_object/10KB | 8.40 µs | 1231 MiB/s |
| b4_convert/from_legacy/serde_json_bytes/wide_object/10MB | 11.25 ms | 889 MiB/s |
| b4_convert/from_legacy/serde_json_bytes/wide_object/1KB | 956 ns | 1097 MiB/s |
| b4_convert/from_legacy/serde_json_bytes/wide_object/1MB | 972.93 µs | 1032 MiB/s |
| b4_convert/from_legacy/simd_json/deeply_nested/100KB | 1.67 ms | 59 MiB/s |
| b4_convert/from_legacy/simd_json/deeply_nested/10KB | 157.96 µs | 63 MiB/s |
| b4_convert/from_legacy/simd_json/deeply_nested/10MB | 397.90 ms | 25 MiB/s |
| b4_convert/from_legacy/simd_json/deeply_nested/1KB | 12.87 µs | 71 MiB/s |
| b4_convert/from_legacy/simd_json/deeply_nested/1MB | 40.27 ms | 25 MiB/s |
| b4_convert/from_legacy/simd_json/entity_heavy/100KB | 239.89 µs | 408 MiB/s |
| b4_convert/from_legacy/simd_json/entity_heavy/10KB | 21.73 µs | 468 MiB/s |
| b4_convert/from_legacy/simd_json/entity_heavy/10MB | 25.22 ms | 397 MiB/s |
| b4_convert/from_legacy/simd_json/entity_heavy/1KB | 2.24 µs | 477 MiB/s |
| b4_convert/from_legacy/simd_json/entity_heavy/1MB | 2.41 ms | 415 MiB/s |
| b4_convert/from_legacy/simd_json/list_heavy/100KB | 136.48 µs | 718 MiB/s |
| b4_convert/from_legacy/simd_json/list_heavy/10KB | 11.59 µs | 889 MiB/s |
| b4_convert/from_legacy/simd_json/list_heavy/10MB | 21.50 ms | 465 MiB/s |
| b4_convert/from_legacy/simd_json/list_heavy/1KB | 1.29 µs | 840 MiB/s |
| b4_convert/from_legacy/simd_json/list_heavy/1MB | 2.06 ms | 486 MiB/s |
| b4_convert/from_legacy/simd_json/number_heavy/100KB | 33.54 µs | 2929 MiB/s |
| b4_convert/from_legacy/simd_json/number_heavy/10KB | 3.34 µs | 2974 MiB/s |
| b4_convert/from_legacy/simd_json/number_heavy/10MB | 6.13 ms | 1631 MiB/s |
| b4_convert/from_legacy/simd_json/number_heavy/1KB | 437 ns | 1692 MiB/s |
| b4_convert/from_legacy/simd_json/number_heavy/1MB | 509.68 µs | 1962 MiB/s |
| b4_convert/from_legacy/simd_json/string_escape_dense/100KB | 7.57 µs | 12968 MiB/s |
| b4_convert/from_legacy/simd_json/string_escape_dense/10KB | 808 ns | 12387 MiB/s |
| b4_convert/from_legacy/simd_json/string_escape_dense/10MB | 1.06 ms | 9424 MiB/s |
| b4_convert/from_legacy/simd_json/string_escape_dense/1KB | 209 ns | 4631 MiB/s |
| b4_convert/from_legacy/simd_json/string_escape_dense/1MB | 91.84 µs | 10889 MiB/s |
| b4_convert/from_legacy/simd_json/string_escape_free/100KB | 19.21 µs | 5083 MiB/s |
| b4_convert/from_legacy/simd_json/string_escape_free/10KB | 1.75 µs | 5631 MiB/s |
| b4_convert/from_legacy/simd_json/string_escape_free/10MB | 2.43 ms | 4124 MiB/s |
| b4_convert/from_legacy/simd_json/string_escape_free/1KB | 300 ns | 3471 MiB/s |
| b4_convert/from_legacy/simd_json/string_escape_free/1MB | 228.26 µs | 4381 MiB/s |
| b4_convert/from_legacy/simd_json/wide_object/100KB | 269.58 µs | 368 MiB/s |
| b4_convert/from_legacy/simd_json/wide_object/10KB | 26.71 µs | 387 MiB/s |
| b4_convert/from_legacy/simd_json/wide_object/10MB | 29.90 ms | 334 MiB/s |
| b4_convert/from_legacy/simd_json/wide_object/1KB | 2.59 µs | 405 MiB/s |
| b4_convert/from_legacy/simd_json/wide_object/1MB | 2.75 ms | 365 MiB/s |
| b4_convert/from_legacy/sonic_rs/deeply_nested/100KB | 2.84 ms | 34 MiB/s |
| b4_convert/from_legacy/sonic_rs/deeply_nested/10KB | 243.50 µs | 41 MiB/s |
| b4_convert/from_legacy/sonic_rs/deeply_nested/10MB | 413.73 ms | 24 MiB/s |
| b4_convert/from_legacy/sonic_rs/deeply_nested/1KB | 19.59 µs | 47 MiB/s |
| b4_convert/from_legacy/sonic_rs/deeply_nested/1MB | 41.81 ms | 24 MiB/s |
| b4_convert/from_legacy/sonic_rs/entity_heavy/100KB | 450.22 µs | 217 MiB/s |
| b4_convert/from_legacy/sonic_rs/entity_heavy/10KB | 42.88 µs | 237 MiB/s |
| b4_convert/from_legacy/sonic_rs/entity_heavy/10MB | 44.86 ms | 223 MiB/s |
| b4_convert/from_legacy/sonic_rs/entity_heavy/1KB | 4.51 µs | 237 MiB/s |
| b4_convert/from_legacy/sonic_rs/entity_heavy/1MB | 4.55 ms | 220 MiB/s |
| b4_convert/from_legacy/sonic_rs/list_heavy/100KB | 218.73 µs | 448 MiB/s |
| b4_convert/from_legacy/sonic_rs/list_heavy/10KB | 19.23 µs | 536 MiB/s |
| b4_convert/from_legacy/sonic_rs/list_heavy/10MB | 28.35 ms | 353 MiB/s |
| b4_convert/from_legacy/sonic_rs/list_heavy/1KB | 1.99 µs | 545 MiB/s |
| b4_convert/from_legacy/sonic_rs/list_heavy/1MB | 2.60 ms | 385 MiB/s |
| b4_convert/from_legacy/sonic_rs/number_heavy/100KB | 52.90 µs | 1857 MiB/s |
| b4_convert/from_legacy/sonic_rs/number_heavy/10KB | 4.94 µs | 2012 MiB/s |
| b4_convert/from_legacy/sonic_rs/number_heavy/10MB | 8.02 ms | 1248 MiB/s |
| b4_convert/from_legacy/sonic_rs/number_heavy/1KB | 619 ns | 1194 MiB/s |
| b4_convert/from_legacy/sonic_rs/number_heavy/1MB | 643.33 µs | 1554 MiB/s |
| b4_convert/from_legacy/sonic_rs/string_escape_dense/100KB | 19.41 µs | 5058 MiB/s |
| b4_convert/from_legacy/sonic_rs/string_escape_dense/10KB | 1.99 µs | 5022 MiB/s |
| b4_convert/from_legacy/sonic_rs/string_escape_dense/10MB | 2.07 ms | 4823 MiB/s |
| b4_convert/from_legacy/sonic_rs/string_escape_dense/1KB | 383 ns | 2529 MiB/s |
| b4_convert/from_legacy/sonic_rs/string_escape_dense/1MB | 205.41 µs | 4869 MiB/s |
| b4_convert/from_legacy/sonic_rs/string_escape_free/100KB | 55.18 µs | 1770 MiB/s |
| b4_convert/from_legacy/sonic_rs/string_escape_free/10KB | 5.00 µs | 1969 MiB/s |
| b4_convert/from_legacy/sonic_rs/string_escape_free/10MB | 5.78 ms | 1731 MiB/s |
| b4_convert/from_legacy/sonic_rs/string_escape_free/1KB | 729 ns | 1430 MiB/s |
| b4_convert/from_legacy/sonic_rs/string_escape_free/1MB | 565.22 µs | 1769 MiB/s |
| b4_convert/from_legacy/sonic_rs/wide_object/100KB | 514.93 µs | 193 MiB/s |
| b4_convert/from_legacy/sonic_rs/wide_object/10KB | 53.48 µs | 193 MiB/s |
| b4_convert/from_legacy/sonic_rs/wide_object/10MB | 54.59 ms | 183 MiB/s |
| b4_convert/from_legacy/sonic_rs/wide_object/1KB | 5.36 µs | 196 MiB/s |
| b4_convert/from_legacy/sonic_rs/wide_object/1MB | 5.42 ms | 185 MiB/s |
| b4_convert/to_legacy/apollo_json/deeply_nested/100KB | 1.78 ms | 55 MiB/s |
| b4_convert/to_legacy/apollo_json/deeply_nested/10KB | 184.19 µs | 54 MiB/s |
| b4_convert/to_legacy/apollo_json/deeply_nested/10MB | 204.56 ms | 49 MiB/s |
| b4_convert/to_legacy/apollo_json/deeply_nested/1KB | 15.65 µs | 59 MiB/s |
| b4_convert/to_legacy/apollo_json/deeply_nested/1MB | 20.04 ms | 50 MiB/s |
| b4_convert/to_legacy/apollo_json/entity_heavy/100KB | 396.95 µs | 246 MiB/s |
| b4_convert/to_legacy/apollo_json/entity_heavy/10KB | 37.92 µs | 268 MiB/s |
| b4_convert/to_legacy/apollo_json/entity_heavy/10MB | 45.21 ms | 221 MiB/s |
| b4_convert/to_legacy/apollo_json/entity_heavy/1KB | 4.17 µs | 256 MiB/s |
| b4_convert/to_legacy/apollo_json/entity_heavy/1MB | 4.20 ms | 238 MiB/s |
| b4_convert/to_legacy/apollo_json/list_heavy/100KB | 333.88 µs | 294 MiB/s |
| b4_convert/to_legacy/apollo_json/list_heavy/10KB | 27.41 µs | 376 MiB/s |
| b4_convert/to_legacy/apollo_json/list_heavy/10MB | 46.55 ms | 215 MiB/s |
| b4_convert/to_legacy/apollo_json/list_heavy/1KB | 3.53 µs | 307 MiB/s |
| b4_convert/to_legacy/apollo_json/list_heavy/1MB | 4.27 ms | 234 MiB/s |
| b4_convert/to_legacy/apollo_json/number_heavy/100KB | 223.19 µs | 440 MiB/s |
| b4_convert/to_legacy/apollo_json/number_heavy/10KB | 19.55 µs | 508 MiB/s |
| b4_convert/to_legacy/apollo_json/number_heavy/10MB | 28.28 ms | 354 MiB/s |
| b4_convert/to_legacy/apollo_json/number_heavy/1KB | 2.11 µs | 351 MiB/s |
| b4_convert/to_legacy/apollo_json/number_heavy/1MB | 2.72 ms | 368 MiB/s |
| b4_convert/to_legacy/apollo_json/string_escape_dense/100KB | 159.33 µs | 616 MiB/s |
| b4_convert/to_legacy/apollo_json/string_escape_dense/10KB | 14.28 µs | 701 MiB/s |
| b4_convert/to_legacy/apollo_json/string_escape_dense/10MB | 21.44 ms | 466 MiB/s |
| b4_convert/to_legacy/apollo_json/string_escape_dense/1KB | 1.58 µs | 611 MiB/s |
| b4_convert/to_legacy/apollo_json/string_escape_dense/1MB | 2.04 ms | 489 MiB/s |
| b4_convert/to_legacy/apollo_json/string_escape_free/100KB | 31.36 µs | 3114 MiB/s |
| b4_convert/to_legacy/apollo_json/string_escape_free/10KB | 3.70 µs | 2658 MiB/s |
| b4_convert/to_legacy/apollo_json/string_escape_free/10MB | 5.03 ms | 1986 MiB/s |
| b4_convert/to_legacy/apollo_json/string_escape_free/1KB | 724 ns | 1439 MiB/s |
| b4_convert/to_legacy/apollo_json/string_escape_free/1MB | 382.38 µs | 2615 MiB/s |
| b4_convert/to_legacy/apollo_json/wide_object/100KB | 440.79 µs | 225 MiB/s |
| b4_convert/to_legacy/apollo_json/wide_object/10KB | 45.40 µs | 228 MiB/s |
| b4_convert/to_legacy/apollo_json/wide_object/10MB | 53.13 ms | 188 MiB/s |
| b4_convert/to_legacy/apollo_json/wide_object/1KB | 5.00 µs | 210 MiB/s |
| b4_convert/to_legacy/apollo_json/wide_object/1MB | 5.07 ms | 198 MiB/s |
| b4_convert/to_legacy/serde_json_bytes/deeply_nested/100KB | 1.47 ms | 67 MiB/s |
| b4_convert/to_legacy/serde_json_bytes/deeply_nested/10KB | 141.50 µs | 70 MiB/s |
| b4_convert/to_legacy/serde_json_bytes/deeply_nested/10MB | 407.91 ms | 25 MiB/s |
| b4_convert/to_legacy/serde_json_bytes/deeply_nested/1KB | 12.39 µs | 74 MiB/s |
| b4_convert/to_legacy/serde_json_bytes/deeply_nested/1MB | 40.85 ms | 24 MiB/s |
| b4_convert/to_legacy/serde_json_bytes/entity_heavy/100KB | 104.19 µs | 938 MiB/s |
| b4_convert/to_legacy/serde_json_bytes/entity_heavy/10KB | 10.01 µs | 1016 MiB/s |
| b4_convert/to_legacy/serde_json_bytes/entity_heavy/10MB | 11.84 ms | 844 MiB/s |
| b4_convert/to_legacy/serde_json_bytes/entity_heavy/1KB | 1.08 µs | 985 MiB/s |
| b4_convert/to_legacy/serde_json_bytes/entity_heavy/1MB | 1.06 ms | 944 MiB/s |
| b4_convert/to_legacy/serde_json_bytes/list_heavy/100KB | 68.78 µs | 1425 MiB/s |
| b4_convert/to_legacy/serde_json_bytes/list_heavy/10KB | 7.29 µs | 1413 MiB/s |
| b4_convert/to_legacy/serde_json_bytes/list_heavy/10MB | 14.29 ms | 700 MiB/s |
| b4_convert/to_legacy/serde_json_bytes/list_heavy/1KB | 775 ns | 1396 MiB/s |
| b4_convert/to_legacy/serde_json_bytes/list_heavy/1MB | 1.10 ms | 906 MiB/s |
| b4_convert/to_legacy/serde_json_bytes/number_heavy/100KB | 30.74 µs | 3196 MiB/s |
| b4_convert/to_legacy/serde_json_bytes/number_heavy/10KB | 2.86 µs | 3473 MiB/s |
| b4_convert/to_legacy/serde_json_bytes/number_heavy/10MB | 5.86 ms | 1707 MiB/s |
| b4_convert/to_legacy/serde_json_bytes/number_heavy/1KB | 345 ns | 2142 MiB/s |
| b4_convert/to_legacy/serde_json_bytes/number_heavy/1MB | 338.21 µs | 2957 MiB/s |
| b4_convert/to_legacy/serde_json_bytes/string_escape_dense/100KB | 1.25 µs | 78414 MiB/s |
| b4_convert/to_legacy/serde_json_bytes/string_escape_dense/10KB | 251 ns | 39862 MiB/s |
| b4_convert/to_legacy/serde_json_bytes/string_escape_dense/10MB | 131.51 µs | 76041 MiB/s |
| b4_convert/to_legacy/serde_json_bytes/string_escape_dense/1KB | 136 ns | 7092 MiB/s |
| b4_convert/to_legacy/serde_json_bytes/string_escape_dense/1MB | 12.97 µs | 77083 MiB/s |
| b4_convert/to_legacy/serde_json_bytes/string_escape_free/100KB | 3.97 µs | 24617 MiB/s |
| b4_convert/to_legacy/serde_json_bytes/string_escape_free/10KB | 497 ns | 19805 MiB/s |
| b4_convert/to_legacy/serde_json_bytes/string_escape_free/10MB | 408.43 µs | 24484 MiB/s |
| b4_convert/to_legacy/serde_json_bytes/string_escape_free/1KB | 174 ns | 6004 MiB/s |
| b4_convert/to_legacy/serde_json_bytes/string_escape_free/1MB | 41.35 µs | 24189 MiB/s |
| b4_convert/to_legacy/serde_json_bytes/wide_object/100KB | 82.25 µs | 1207 MiB/s |
| b4_convert/to_legacy/serde_json_bytes/wide_object/10KB | 8.11 µs | 1275 MiB/s |
| b4_convert/to_legacy/serde_json_bytes/wide_object/10MB | 10.58 ms | 946 MiB/s |
| b4_convert/to_legacy/serde_json_bytes/wide_object/1KB | 945 ns | 1109 MiB/s |
| b4_convert/to_legacy/serde_json_bytes/wide_object/1MB | 949.67 µs | 1058 MiB/s |
| b4_convert/to_legacy/simd_json/deeply_nested/100KB | 1.69 ms | 58 MiB/s |
| b4_convert/to_legacy/simd_json/deeply_nested/10KB | 168.83 µs | 59 MiB/s |
| b4_convert/to_legacy/simd_json/deeply_nested/10MB | 234.95 ms | 43 MiB/s |
| b4_convert/to_legacy/simd_json/deeply_nested/1KB | 14.78 µs | 62 MiB/s |
| b4_convert/to_legacy/simd_json/deeply_nested/1MB | 23.12 ms | 43 MiB/s |
| b4_convert/to_legacy/simd_json/entity_heavy/100KB | 349.44 µs | 280 MiB/s |
| b4_convert/to_legacy/simd_json/entity_heavy/10KB | 34.04 µs | 299 MiB/s |
| b4_convert/to_legacy/simd_json/entity_heavy/10MB | 37.40 ms | 267 MiB/s |
| b4_convert/to_legacy/simd_json/entity_heavy/1KB | 3.59 µs | 298 MiB/s |
| b4_convert/to_legacy/simd_json/entity_heavy/1MB | 3.61 ms | 277 MiB/s |
| b4_convert/to_legacy/simd_json/list_heavy/100KB | 163.99 µs | 598 MiB/s |
| b4_convert/to_legacy/simd_json/list_heavy/10KB | 13.99 µs | 736 MiB/s |
| b4_convert/to_legacy/simd_json/list_heavy/10MB | 23.35 ms | 428 MiB/s |
| b4_convert/to_legacy/simd_json/list_heavy/1KB | 1.55 µs | 699 MiB/s |
| b4_convert/to_legacy/simd_json/list_heavy/1MB | 2.14 ms | 468 MiB/s |
| b4_convert/to_legacy/simd_json/number_heavy/100KB | 42.94 µs | 2288 MiB/s |
| b4_convert/to_legacy/simd_json/number_heavy/10KB | 4.30 µs | 2312 MiB/s |
| b4_convert/to_legacy/simd_json/number_heavy/10MB | 7.96 ms | 1257 MiB/s |
| b4_convert/to_legacy/simd_json/number_heavy/1KB | 537 ns | 1375 MiB/s |
| b4_convert/to_legacy/simd_json/number_heavy/1MB | 541.27 µs | 1848 MiB/s |
| b4_convert/to_legacy/simd_json/string_escape_dense/100KB | 8.79 µs | 11172 MiB/s |
| b4_convert/to_legacy/simd_json/string_escape_dense/10KB | 969 ns | 10324 MiB/s |
| b4_convert/to_legacy/simd_json/string_escape_dense/10MB | 1.13 ms | 8886 MiB/s |
| b4_convert/to_legacy/simd_json/string_escape_dense/1KB | 269 ns | 3593 MiB/s |
| b4_convert/to_legacy/simd_json/string_escape_dense/1MB | 103.47 µs | 9665 MiB/s |
| b4_convert/to_legacy/simd_json/string_escape_free/100KB | 22.57 µs | 4328 MiB/s |
| b4_convert/to_legacy/simd_json/string_escape_free/10KB | 2.11 µs | 4667 MiB/s |
| b4_convert/to_legacy/simd_json/string_escape_free/10MB | 2.55 ms | 3928 MiB/s |
| b4_convert/to_legacy/simd_json/string_escape_free/1KB | 400 ns | 2603 MiB/s |
| b4_convert/to_legacy/simd_json/string_escape_free/1MB | 248.38 µs | 4027 MiB/s |
| b4_convert/to_legacy/simd_json/wide_object/100KB | 433.77 µs | 229 MiB/s |
| b4_convert/to_legacy/simd_json/wide_object/10KB | 44.50 µs | 232 MiB/s |
| b4_convert/to_legacy/simd_json/wide_object/10MB | 47.31 ms | 211 MiB/s |
| b4_convert/to_legacy/simd_json/wide_object/1KB | 4.79 µs | 219 MiB/s |
| b4_convert/to_legacy/simd_json/wide_object/1MB | 4.48 ms | 224 MiB/s |
| b4_convert/to_legacy/sonic_rs/deeply_nested/100KB | 1.77 ms | 55 MiB/s |
| b4_convert/to_legacy/sonic_rs/deeply_nested/10KB | 178.16 µs | 56 MiB/s |
| b4_convert/to_legacy/sonic_rs/deeply_nested/10MB | 243.75 ms | 41 MiB/s |
| b4_convert/to_legacy/sonic_rs/deeply_nested/1KB | 15.44 µs | 59 MiB/s |
| b4_convert/to_legacy/sonic_rs/deeply_nested/1MB | 23.45 ms | 43 MiB/s |
| b4_convert/to_legacy/sonic_rs/entity_heavy/100KB | 387.27 µs | 252 MiB/s |
| b4_convert/to_legacy/sonic_rs/entity_heavy/10KB | 36.28 µs | 280 MiB/s |
| b4_convert/to_legacy/sonic_rs/entity_heavy/10MB | 39.05 ms | 256 MiB/s |
| b4_convert/to_legacy/sonic_rs/entity_heavy/1KB | 3.87 µs | 276 MiB/s |
| b4_convert/to_legacy/sonic_rs/entity_heavy/1MB | 3.85 ms | 260 MiB/s |
| b4_convert/to_legacy/sonic_rs/list_heavy/100KB | 229.81 µs | 426 MiB/s |
| b4_convert/to_legacy/sonic_rs/list_heavy/10KB | 18.67 µs | 552 MiB/s |
| b4_convert/to_legacy/sonic_rs/list_heavy/10MB | 27.51 ms | 364 MiB/s |
| b4_convert/to_legacy/sonic_rs/list_heavy/1KB | 1.80 µs | 600 MiB/s |
| b4_convert/to_legacy/sonic_rs/list_heavy/1MB | 2.57 ms | 389 MiB/s |
| b4_convert/to_legacy/sonic_rs/number_heavy/100KB | 67.79 µs | 1449 MiB/s |
| b4_convert/to_legacy/sonic_rs/number_heavy/10KB | 5.44 µs | 1825 MiB/s |
| b4_convert/to_legacy/sonic_rs/number_heavy/10MB | 8.84 ms | 1132 MiB/s |
| b4_convert/to_legacy/sonic_rs/number_heavy/1KB | 598 ns | 1237 MiB/s |
| b4_convert/to_legacy/sonic_rs/number_heavy/1MB | 731.23 µs | 1368 MiB/s |
| b4_convert/to_legacy/sonic_rs/string_escape_dense/100KB | 9.62 µs | 10206 MiB/s |
| b4_convert/to_legacy/sonic_rs/string_escape_dense/10KB | 1.04 µs | 9629 MiB/s |
| b4_convert/to_legacy/sonic_rs/string_escape_dense/10MB | 1.15 ms | 8708 MiB/s |
| b4_convert/to_legacy/sonic_rs/string_escape_dense/1KB | 283 ns | 3423 MiB/s |
| b4_convert/to_legacy/sonic_rs/string_escape_dense/1MB | 110.79 µs | 9026 MiB/s |
| b4_convert/to_legacy/sonic_rs/string_escape_free/100KB | 26.07 µs | 3746 MiB/s |
| b4_convert/to_legacy/sonic_rs/string_escape_free/10KB | 2.48 µs | 3962 MiB/s |
| b4_convert/to_legacy/sonic_rs/string_escape_free/10MB | 2.73 ms | 3657 MiB/s |
| b4_convert/to_legacy/sonic_rs/string_escape_free/1KB | 433 ns | 2408 MiB/s |
| b4_convert/to_legacy/sonic_rs/string_escape_free/1MB | 273.05 µs | 3663 MiB/s |
| b4_convert/to_legacy/sonic_rs/wide_object/100KB | 466.35 µs | 213 MiB/s |
| b4_convert/to_legacy/sonic_rs/wide_object/10KB | 47.73 µs | 217 MiB/s |
| b4_convert/to_legacy/sonic_rs/wide_object/10MB | 48.29 ms | 207 MiB/s |
| b4_convert/to_legacy/sonic_rs/wide_object/1KB | 5.32 µs | 197 MiB/s |
| b4_convert/to_legacy/sonic_rs/wide_object/1MB | 4.78 ms | 210 MiB/s |
