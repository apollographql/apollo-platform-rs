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
`memchr` and `simdutf8` plus word-at-a-time skips); its raw parse throughput
trails the SIMD stacks — `b1_split` separates the parse and serialize sides.
B5 reports memory rather than time and is recorded in `MEMORY.md`.

| Benchmark | Median | Throughput |
|---|---|---|
| b1_pass_through/sparse_mutation/apollo_json/deeply_nested/100KB | 2.42 ms | 41 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/deeply_nested/10KB | 243.41 µs | 41 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/deeply_nested/10MB | 257.58 ms | 39 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/deeply_nested/1KB | 23.89 µs | 38 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/deeply_nested/1MB | 25.00 ms | 40 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/entity_heavy/100KB | 320.79 µs | 305 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/entity_heavy/10KB | 33.74 µs | 301 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/entity_heavy/10MB | 35.35 ms | 283 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/entity_heavy/1KB | 5.21 µs | 205 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/entity_heavy/1MB | 3.34 ms | 299 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/list_heavy/100KB | 416.91 µs | 235 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/list_heavy/10KB | 30.36 µs | 339 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/list_heavy/10MB | 59.22 ms | 169 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/list_heavy/1KB | 4.89 µs | 221 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/list_heavy/1MB | 5.59 ms | 179 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/number_heavy/100KB | 257.63 µs | 381 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/number_heavy/10KB | 19.82 µs | 501 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/number_heavy/10MB | 31.49 ms | 318 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/number_heavy/1KB | 2.39 µs | 309 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/number_heavy/1MB | 3.07 ms | 326 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/string_escape_dense/100KB | 90.98 µs | 1079 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/string_escape_dense/10KB | 12.95 µs | 773 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/string_escape_dense/10MB | 16.68 ms | 600 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/string_escape_dense/1KB | 3.18 µs | 305 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/string_escape_dense/1MB | 1.54 ms | 648 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/string_escape_free/100KB | 59.36 µs | 1645 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/string_escape_free/10KB | 8.11 µs | 1212 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/string_escape_free/10MB | 6.23 ms | 1605 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/string_escape_free/1KB | 2.43 µs | 429 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/string_escape_free/1MB | 594.92 µs | 1681 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/wide_object/100KB | 553.75 µs | 179 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/wide_object/10KB | 58.12 µs | 178 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/wide_object/10MB | 59.87 ms | 167 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/wide_object/1KB | 7.98 µs | 131 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/wide_object/1MB | 5.88 ms | 171 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/deeply_nested/100KB | 2.54 ms | 39 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/deeply_nested/10KB | 248.64 µs | 40 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/deeply_nested/10MB | 881.17 ms | 11 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/deeply_nested/1KB | 21.86 µs | 42 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/deeply_nested/1MB | 73.38 ms | 14 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/entity_heavy/100KB | 461.82 µs | 212 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/entity_heavy/10KB | 47.13 µs | 216 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/entity_heavy/10MB | 49.93 ms | 200 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/entity_heavy/1KB | 5.45 µs | 196 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/entity_heavy/1MB | 4.86 ms | 206 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/list_heavy/100KB | 523.61 µs | 187 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/list_heavy/10KB | 44.92 µs | 229 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/list_heavy/10MB | 65.60 ms | 152 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/list_heavy/1KB | 5.26 µs | 206 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/list_heavy/1MB | 6.04 ms | 165 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/number_heavy/100KB | 332.15 µs | 296 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/number_heavy/10KB | 32.12 µs | 309 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/number_heavy/10MB | 43.21 ms | 231 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/number_heavy/1KB | 3.16 µs | 234 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/number_heavy/1MB | 3.88 ms | 258 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/string_escape_dense/100KB | 213.36 µs | 460 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/string_escape_dense/10KB | 18.07 µs | 554 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/string_escape_dense/10MB | 35.91 ms | 278 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/string_escape_dense/1KB | 1.96 µs | 493 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/string_escape_dense/1MB | 3.35 ms | 298 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/string_escape_free/100KB | 67.75 µs | 1442 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/string_escape_free/10KB | 7.73 µs | 1272 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/string_escape_free/10MB | 9.88 ms | 1012 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/string_escape_free/1KB | 1.35 µs | 771 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/string_escape_free/1MB | 716.50 µs | 1396 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/wide_object/100KB | 594.52 µs | 167 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/wide_object/10KB | 60.94 µs | 170 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/wide_object/10MB | 64.14 ms | 156 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/wide_object/1KB | 6.92 µs | 152 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/wide_object/1MB | 6.22 ms | 161 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/deeply_nested/100KB | 1.85 ms | 53 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/deeply_nested/10KB | 187.38 µs | 53 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/deeply_nested/10MB | 206.06 ms | 49 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/deeply_nested/1KB | 16.35 µs | 56 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/deeply_nested/1MB | 19.80 ms | 51 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/entity_heavy/100KB | 371.21 µs | 263 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/entity_heavy/10KB | 36.03 µs | 282 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/entity_heavy/10MB | 40.67 ms | 246 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/entity_heavy/1KB | 4.33 µs | 247 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/entity_heavy/1MB | 3.91 ms | 256 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/list_heavy/100KB | 448.01 µs | 219 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/list_heavy/10KB | 36.21 µs | 285 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/list_heavy/10MB | 60.95 ms | 164 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/list_heavy/1KB | 4.48 µs | 242 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/list_heavy/1MB | 5.86 ms | 171 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/number_heavy/100KB | 315.66 µs | 311 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/number_heavy/10KB | 27.46 µs | 362 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/number_heavy/10MB | 42.04 ms | 238 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/number_heavy/1KB | 2.76 µs | 268 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/number_heavy/1MB | 3.74 ms | 267 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/string_escape_dense/100KB | 131.21 µs | 748 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/string_escape_dense/10KB | 12.27 µs | 815 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/string_escape_dense/10MB | 24.79 ms | 403 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/string_escape_dense/1KB | 1.37 µs | 707 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/string_escape_dense/1MB | 2.12 ms | 471 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/string_escape_free/100KB | 57.60 µs | 1696 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/string_escape_free/10KB | 5.94 µs | 1655 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/string_escape_free/10MB | 8.49 ms | 1178 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/string_escape_free/1KB | 1.10 µs | 945 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/string_escape_free/1MB | 705.68 µs | 1417 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/wide_object/100KB | 500.87 µs | 198 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/wide_object/10KB | 53.38 µs | 194 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/wide_object/10MB | 60.16 ms | 166 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/wide_object/1KB | 6.00 µs | 175 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/wide_object/1MB | 5.40 ms | 186 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/deeply_nested/100KB | 2.66 ms | 37 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/deeply_nested/10KB | 271.76 µs | 36 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/deeply_nested/10MB | 307.11 ms | 33 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/deeply_nested/1KB | 23.98 µs | 38 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/deeply_nested/1MB | 28.66 ms | 35 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/entity_heavy/100KB | 170.91 µs | 572 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/entity_heavy/10KB | 19.14 µs | 531 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/entity_heavy/10MB | 18.71 ms | 534 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/entity_heavy/1KB | 3.52 µs | 304 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/entity_heavy/1MB | 1.69 ms | 591 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/list_heavy/100KB | 315.16 µs | 311 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/list_heavy/10KB | 29.18 µs | 353 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/list_heavy/10MB | 40.83 ms | 245 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/list_heavy/1KB | 4.65 µs | 233 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/list_heavy/1MB | 3.81 ms | 262 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/number_heavy/100KB | 388.45 µs | 253 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/number_heavy/10KB | 37.03 µs | 268 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/number_heavy/10MB | 47.27 ms | 212 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/number_heavy/1KB | 3.45 µs | 214 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/number_heavy/1MB | 4.43 ms | 226 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/string_escape_dense/100KB | 160.93 µs | 610 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/string_escape_dense/10KB | 16.34 µs | 612 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/string_escape_dense/10MB | 25.43 ms | 393 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/string_escape_dense/1KB | 1.97 µs | 492 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/string_escape_dense/1MB | 2.27 ms | 440 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/string_escape_free/100KB | 27.37 µs | 3568 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/string_escape_free/10KB | 3.72 µs | 2643 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/string_escape_free/10MB | 5.04 ms | 1986 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/string_escape_free/1KB | 1.33 µs | 783 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/string_escape_free/1MB | 285.66 µs | 3501 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/wide_object/100KB | 288.37 µs | 344 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/wide_object/10KB | 37.64 µs | 275 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/wide_object/10MB | 34.63 ms | 289 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/wide_object/1KB | 5.11 µs | 205 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/wide_object/1MB | 3.02 ms | 332 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/deeply_nested/100KB | 1.97 ms | 50 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/deeply_nested/10KB | 200.48 µs | 49 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/deeply_nested/10MB | 204.45 ms | 49 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/deeply_nested/1KB | 18.64 µs | 49 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/deeply_nested/1MB | 20.21 ms | 49 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/entity_heavy/100KB | 319.15 µs | 306 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/entity_heavy/10KB | 31.80 µs | 320 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/entity_heavy/10MB | 33.87 ms | 295 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/entity_heavy/1KB | 3.57 µs | 299 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/entity_heavy/1MB | 3.32 ms | 301 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/list_heavy/100KB | 422.11 µs | 232 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/list_heavy/10KB | 28.52 µs | 361 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/list_heavy/10MB | 57.18 ms | 175 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/list_heavy/1KB | 3.31 µs | 327 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/list_heavy/1MB | 5.54 ms | 180 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/number_heavy/100KB | 212.75 µs | 462 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/number_heavy/10KB | 16.28 µs | 610 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/number_heavy/10MB | 28.59 ms | 350 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/number_heavy/1KB | 1.70 µs | 435 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/number_heavy/1MB | 2.74 ms | 364 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/string_escape_dense/100KB | 85.00 µs | 1155 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/string_escape_dense/10KB | 9.19 µs | 1089 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/string_escape_dense/10MB | 16.79 ms | 596 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/string_escape_dense/1KB | 1.16 µs | 835 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/string_escape_dense/1MB | 1.48 ms | 677 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/string_escape_free/100KB | 57.77 µs | 1690 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/string_escape_free/10KB | 6.08 µs | 1617 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/string_escape_free/10MB | 6.17 ms | 1621 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/string_escape_free/1KB | 974 ns | 1071 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/string_escape_free/1MB | 592.60 µs | 1688 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/wide_object/100KB | 553.27 µs | 179 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/wide_object/10KB | 55.16 µs | 188 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/wide_object/10MB | 60.10 ms | 166 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/wide_object/1KB | 5.55 µs | 189 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/wide_object/1MB | 6.05 ms | 166 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/deeply_nested/100KB | 2.45 ms | 40 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/deeply_nested/10KB | 240.04 µs | 41 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/deeply_nested/10MB | 635.95 ms | 16 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/deeply_nested/1KB | 21.26 µs | 43 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/deeply_nested/1MB | 65.64 ms | 15 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/entity_heavy/100KB | 459.88 µs | 213 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/entity_heavy/10KB | 46.74 µs | 218 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/entity_heavy/10MB | 50.97 ms | 196 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/entity_heavy/1KB | 4.99 µs | 214 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/entity_heavy/1MB | 4.84 ms | 207 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/list_heavy/100KB | 506.44 µs | 193 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/list_heavy/10KB | 46.18 µs | 223 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/list_heavy/10MB | 66.70 ms | 150 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/list_heavy/1KB | 4.81 µs | 225 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/list_heavy/1MB | 6.30 ms | 159 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/number_heavy/100KB | 332.77 µs | 295 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/number_heavy/10KB | 31.09 µs | 319 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/number_heavy/10MB | 43.40 ms | 230 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/number_heavy/1KB | 2.79 µs | 265 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/number_heavy/1MB | 3.91 ms | 256 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/string_escape_dense/100KB | 257.16 µs | 382 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/string_escape_dense/10KB | 19.40 µs | 516 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/string_escape_dense/10MB | 36.20 ms | 276 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/string_escape_dense/1KB | 2.39 µs | 405 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/string_escape_dense/1MB | 3.39 ms | 295 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/string_escape_free/100KB | 65.80 µs | 1484 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/string_escape_free/10KB | 7.53 µs | 1306 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/string_escape_free/10MB | 9.96 ms | 1004 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/string_escape_free/1KB | 1.19 µs | 873 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/string_escape_free/1MB | 732.13 µs | 1366 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/wide_object/100KB | 600.25 µs | 165 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/wide_object/10KB | 60.10 µs | 172 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/wide_object/10MB | 64.39 ms | 155 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/wide_object/1KB | 6.61 µs | 159 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/wide_object/1MB | 6.51 ms | 154 MiB/s |
| b1_pass_through/zero_mutation/simd_json/deeply_nested/100KB | 1.77 ms | 55 MiB/s |
| b1_pass_through/zero_mutation/simd_json/deeply_nested/10KB | 178.99 µs | 55 MiB/s |
| b1_pass_through/zero_mutation/simd_json/deeply_nested/10MB | 193.27 ms | 52 MiB/s |
| b1_pass_through/zero_mutation/simd_json/deeply_nested/1KB | 15.45 µs | 59 MiB/s |
| b1_pass_through/zero_mutation/simd_json/deeply_nested/1MB | 18.80 ms | 53 MiB/s |
| b1_pass_through/zero_mutation/simd_json/entity_heavy/100KB | 368.87 µs | 265 MiB/s |
| b1_pass_through/zero_mutation/simd_json/entity_heavy/10KB | 35.77 µs | 284 MiB/s |
| b1_pass_through/zero_mutation/simd_json/entity_heavy/10MB | 40.50 ms | 247 MiB/s |
| b1_pass_through/zero_mutation/simd_json/entity_heavy/1KB | 3.90 µs | 274 MiB/s |
| b1_pass_through/zero_mutation/simd_json/entity_heavy/1MB | 3.81 ms | 262 MiB/s |
| b1_pass_through/zero_mutation/simd_json/list_heavy/100KB | 438.38 µs | 224 MiB/s |
| b1_pass_through/zero_mutation/simd_json/list_heavy/10KB | 35.52 µs | 290 MiB/s |
| b1_pass_through/zero_mutation/simd_json/list_heavy/10MB | 58.69 ms | 170 MiB/s |
| b1_pass_through/zero_mutation/simd_json/list_heavy/1KB | 3.97 µs | 273 MiB/s |
| b1_pass_through/zero_mutation/simd_json/list_heavy/1MB | 5.49 ms | 182 MiB/s |
| b1_pass_through/zero_mutation/simd_json/number_heavy/100KB | 305.56 µs | 322 MiB/s |
| b1_pass_through/zero_mutation/simd_json/number_heavy/10KB | 26.82 µs | 370 MiB/s |
| b1_pass_through/zero_mutation/simd_json/number_heavy/10MB | 40.26 ms | 248 MiB/s |
| b1_pass_through/zero_mutation/simd_json/number_heavy/1KB | 2.47 µs | 300 MiB/s |
| b1_pass_through/zero_mutation/simd_json/number_heavy/1MB | 3.67 ms | 272 MiB/s |
| b1_pass_through/zero_mutation/simd_json/string_escape_dense/100KB | 132.55 µs | 741 MiB/s |
| b1_pass_through/zero_mutation/simd_json/string_escape_dense/10KB | 13.60 µs | 736 MiB/s |
| b1_pass_through/zero_mutation/simd_json/string_escape_dense/10MB | 24.61 ms | 406 MiB/s |
| b1_pass_through/zero_mutation/simd_json/string_escape_dense/1KB | 1.64 µs | 590 MiB/s |
| b1_pass_through/zero_mutation/simd_json/string_escape_dense/1MB | 2.16 ms | 464 MiB/s |
| b1_pass_through/zero_mutation/simd_json/string_escape_free/100KB | 57.13 µs | 1710 MiB/s |
| b1_pass_through/zero_mutation/simd_json/string_escape_free/10KB | 5.71 µs | 1723 MiB/s |
| b1_pass_through/zero_mutation/simd_json/string_escape_free/10MB | 8.41 ms | 1189 MiB/s |
| b1_pass_through/zero_mutation/simd_json/string_escape_free/1KB | 938 ns | 1112 MiB/s |
| b1_pass_through/zero_mutation/simd_json/string_escape_free/1MB | 702.90 µs | 1423 MiB/s |
| b1_pass_through/zero_mutation/simd_json/wide_object/100KB | 501.08 µs | 198 MiB/s |
| b1_pass_through/zero_mutation/simd_json/wide_object/10KB | 50.63 µs | 204 MiB/s |
| b1_pass_through/zero_mutation/simd_json/wide_object/10MB | 58.57 ms | 171 MiB/s |
| b1_pass_through/zero_mutation/simd_json/wide_object/1KB | 5.46 µs | 192 MiB/s |
| b1_pass_through/zero_mutation/simd_json/wide_object/1MB | 5.41 ms | 186 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/deeply_nested/100KB | 718.42 µs | 136 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/deeply_nested/10KB | 72.55 µs | 136 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/deeply_nested/10MB | 82.12 ms | 122 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/deeply_nested/1KB | 7.05 µs | 130 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/deeply_nested/1MB | 7.27 ms | 138 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/entity_heavy/100KB | 163.89 µs | 597 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/entity_heavy/10KB | 17.44 µs | 583 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/entity_heavy/10MB | 17.66 ms | 566 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/entity_heavy/1KB | 2.01 µs | 531 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/entity_heavy/1MB | 1.68 ms | 597 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/list_heavy/100KB | 323.23 µs | 303 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/list_heavy/10KB | 26.81 µs | 384 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/list_heavy/10MB | 39.46 ms | 253 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/list_heavy/1KB | 2.87 µs | 377 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/list_heavy/1MB | 3.85 ms | 260 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/number_heavy/100KB | 239.63 µs | 410 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/number_heavy/10KB | 21.67 µs | 458 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/number_heavy/10MB | 29.55 ms | 338 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/number_heavy/1KB | 1.81 µs | 408 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/number_heavy/1MB | 2.86 ms | 349 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/string_escape_dense/100KB | 159.54 µs | 615 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/string_escape_dense/10KB | 16.33 µs | 613 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/string_escape_dense/10MB | 24.74 ms | 404 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/string_escape_dense/1KB | 1.69 µs | 573 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/string_escape_dense/1MB | 2.29 ms | 437 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/string_escape_free/100KB | 21.85 µs | 4469 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/string_escape_free/10KB | 2.52 µs | 3901 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/string_escape_free/10MB | 3.30 ms | 3033 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/string_escape_free/1KB | 530 ns | 1966 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/string_escape_free/1MB | 236.62 µs | 4227 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/wide_object/100KB | 272.83 µs | 364 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/wide_object/10KB | 26.06 µs | 397 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/wide_object/10MB | 31.24 ms | 320 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/wide_object/1KB | 2.84 µs | 369 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/wide_object/1MB | 3.02 ms | 333 MiB/s |
| b1_split/parse_only/apollo_json/deeply_nested/100KB | 1.49 ms | 66 MiB/s |
| b1_split/parse_only/apollo_json/deeply_nested/10KB | 150.58 µs | 66 MiB/s |
| b1_split/parse_only/apollo_json/deeply_nested/10MB | 151.22 ms | 66 MiB/s |
| b1_split/parse_only/apollo_json/deeply_nested/1KB | 14.47 µs | 63 MiB/s |
| b1_split/parse_only/apollo_json/deeply_nested/1MB | 15.28 ms | 65 MiB/s |
| b1_split/parse_only/apollo_json/entity_heavy/100KB | 237.52 µs | 412 MiB/s |
| b1_split/parse_only/apollo_json/entity_heavy/10KB | 24.03 µs | 423 MiB/s |
| b1_split/parse_only/apollo_json/entity_heavy/10MB | 24.18 ms | 413 MiB/s |
| b1_split/parse_only/apollo_json/entity_heavy/1KB | 2.69 µs | 397 MiB/s |
| b1_split/parse_only/apollo_json/entity_heavy/1MB | 2.43 ms | 412 MiB/s |
| b1_split/parse_only/apollo_json/list_heavy/100KB | 230.11 µs | 426 MiB/s |
| b1_split/parse_only/apollo_json/list_heavy/10KB | 17.81 µs | 579 MiB/s |
| b1_split/parse_only/apollo_json/list_heavy/10MB | 30.23 ms | 331 MiB/s |
| b1_split/parse_only/apollo_json/list_heavy/1KB | 2.09 µs | 518 MiB/s |
| b1_split/parse_only/apollo_json/list_heavy/1MB | 2.96 ms | 338 MiB/s |
| b1_split/parse_only/apollo_json/number_heavy/100KB | 115.29 µs | 852 MiB/s |
| b1_split/parse_only/apollo_json/number_heavy/10KB | 10.58 µs | 939 MiB/s |
| b1_split/parse_only/apollo_json/number_heavy/10MB | 15.80 ms | 633 MiB/s |
| b1_split/parse_only/apollo_json/number_heavy/1KB | 1.14 µs | 649 MiB/s |
| b1_split/parse_only/apollo_json/number_heavy/1MB | 1.53 ms | 653 MiB/s |
| b1_split/parse_only/apollo_json/string_escape_dense/100KB | 81.40 µs | 1206 MiB/s |
| b1_split/parse_only/apollo_json/string_escape_dense/10KB | 8.13 µs | 1231 MiB/s |
| b1_split/parse_only/apollo_json/string_escape_dense/10MB | 16.15 ms | 619 MiB/s |
| b1_split/parse_only/apollo_json/string_escape_dense/1KB | 978 ns | 990 MiB/s |
| b1_split/parse_only/apollo_json/string_escape_dense/1MB | 1.43 ms | 699 MiB/s |
| b1_split/parse_only/apollo_json/string_escape_free/100KB | 51.96 µs | 1880 MiB/s |
| b1_split/parse_only/apollo_json/string_escape_free/10KB | 5.40 µs | 1820 MiB/s |
| b1_split/parse_only/apollo_json/string_escape_free/10MB | 5.12 ms | 1952 MiB/s |
| b1_split/parse_only/apollo_json/string_escape_free/1KB | 801 ns | 1302 MiB/s |
| b1_split/parse_only/apollo_json/string_escape_free/1MB | 512.21 µs | 1952 MiB/s |
| b1_split/parse_only/apollo_json/wide_object/100KB | 450.92 µs | 220 MiB/s |
| b1_split/parse_only/apollo_json/wide_object/10KB | 45.80 µs | 226 MiB/s |
| b1_split/parse_only/apollo_json/wide_object/10MB | 46.95 ms | 213 MiB/s |
| b1_split/parse_only/apollo_json/wide_object/1KB | 4.42 µs | 237 MiB/s |
| b1_split/parse_only/apollo_json/wide_object/1MB | 4.61 ms | 218 MiB/s |
| b1_split/parse_only/serde_json_bytes/deeply_nested/100KB | 1.36 ms | 72 MiB/s |
| b1_split/parse_only/serde_json_bytes/deeply_nested/10KB | 138.91 µs | 71 MiB/s |
| b1_split/parse_only/serde_json_bytes/deeply_nested/10MB | 155.63 ms | 64 MiB/s |
| b1_split/parse_only/serde_json_bytes/deeply_nested/1KB | 12.94 µs | 71 MiB/s |
| b1_split/parse_only/serde_json_bytes/deeply_nested/1MB | 15.07 ms | 66 MiB/s |
| b1_split/parse_only/serde_json_bytes/entity_heavy/100KB | 326.06 µs | 300 MiB/s |
| b1_split/parse_only/serde_json_bytes/entity_heavy/10KB | 32.45 µs | 313 MiB/s |
| b1_split/parse_only/serde_json_bytes/entity_heavy/10MB | 33.60 ms | 298 MiB/s |
| b1_split/parse_only/serde_json_bytes/entity_heavy/1KB | 3.38 µs | 316 MiB/s |
| b1_split/parse_only/serde_json_bytes/entity_heavy/1MB | 3.33 ms | 300 MiB/s |
| b1_split/parse_only/serde_json_bytes/list_heavy/100KB | 330.48 µs | 297 MiB/s |
| b1_split/parse_only/serde_json_bytes/list_heavy/10KB | 29.26 µs | 352 MiB/s |
| b1_split/parse_only/serde_json_bytes/list_heavy/10MB | 40.23 ms | 249 MiB/s |
| b1_split/parse_only/serde_json_bytes/list_heavy/1KB | 2.98 µs | 363 MiB/s |
| b1_split/parse_only/serde_json_bytes/list_heavy/1MB | 3.74 ms | 268 MiB/s |
| b1_split/parse_only/serde_json_bytes/number_heavy/100KB | 199.35 µs | 493 MiB/s |
| b1_split/parse_only/serde_json_bytes/number_heavy/10KB | 18.52 µs | 536 MiB/s |
| b1_split/parse_only/serde_json_bytes/number_heavy/10MB | 22.82 ms | 438 MiB/s |
| b1_split/parse_only/serde_json_bytes/number_heavy/1KB | 1.57 µs | 470 MiB/s |
| b1_split/parse_only/serde_json_bytes/number_heavy/1MB | 2.21 ms | 453 MiB/s |
| b1_split/parse_only/serde_json_bytes/string_escape_dense/100KB | 127.71 µs | 769 MiB/s |
| b1_split/parse_only/serde_json_bytes/string_escape_dense/10KB | 12.67 µs | 790 MiB/s |
| b1_split/parse_only/serde_json_bytes/string_escape_dense/10MB | 24.92 ms | 401 MiB/s |
| b1_split/parse_only/serde_json_bytes/string_escape_dense/1KB | 1.54 µs | 628 MiB/s |
| b1_split/parse_only/serde_json_bytes/string_escape_dense/1MB | 2.34 ms | 427 MiB/s |
| b1_split/parse_only/serde_json_bytes/string_escape_free/100KB | 24.28 µs | 4022 MiB/s |
| b1_split/parse_only/serde_json_bytes/string_escape_free/10KB | 2.79 µs | 3529 MiB/s |
| b1_split/parse_only/serde_json_bytes/string_escape_free/10MB | 3.84 ms | 2605 MiB/s |
| b1_split/parse_only/serde_json_bytes/string_escape_free/1KB | 474 ns | 2200 MiB/s |
| b1_split/parse_only/serde_json_bytes/string_escape_free/1MB | 312.23 µs | 3203 MiB/s |
| b1_split/parse_only/serde_json_bytes/wide_object/100KB | 443.43 µs | 224 MiB/s |
| b1_split/parse_only/serde_json_bytes/wide_object/10KB | 44.62 µs | 232 MiB/s |
| b1_split/parse_only/serde_json_bytes/wide_object/10MB | 45.56 ms | 220 MiB/s |
| b1_split/parse_only/serde_json_bytes/wide_object/1KB | 4.79 µs | 219 MiB/s |
| b1_split/parse_only/serde_json_bytes/wide_object/1MB | 4.50 ms | 223 MiB/s |
| b1_split/parse_only/simd_json/deeply_nested/100KB | 738.31 µs | 133 MiB/s |
| b1_split/parse_only/simd_json/deeply_nested/10KB | 75.97 µs | 130 MiB/s |
| b1_split/parse_only/simd_json/deeply_nested/10MB | 80.44 ms | 124 MiB/s |
| b1_split/parse_only/simd_json/deeply_nested/1KB | 7.14 µs | 129 MiB/s |
| b1_split/parse_only/simd_json/deeply_nested/1MB | 8.14 ms | 123 MiB/s |
| b1_split/parse_only/simd_json/entity_heavy/100KB | 176.59 µs | 554 MiB/s |
| b1_split/parse_only/simd_json/entity_heavy/10KB | 17.97 µs | 566 MiB/s |
| b1_split/parse_only/simd_json/entity_heavy/10MB | 20.53 ms | 487 MiB/s |
| b1_split/parse_only/simd_json/entity_heavy/1KB | 2.02 µs | 528 MiB/s |
| b1_split/parse_only/simd_json/entity_heavy/1MB | 1.77 ms | 565 MiB/s |
| b1_split/parse_only/simd_json/list_heavy/100KB | 184.58 µs | 531 MiB/s |
| b1_split/parse_only/simd_json/list_heavy/10KB | 16.81 µs | 613 MiB/s |
| b1_split/parse_only/simd_json/list_heavy/10MB | 28.18 ms | 355 MiB/s |
| b1_split/parse_only/simd_json/list_heavy/1KB | 2.03 µs | 534 MiB/s |
| b1_split/parse_only/simd_json/list_heavy/1MB | 2.59 ms | 387 MiB/s |
| b1_split/parse_only/simd_json/number_heavy/100KB | 160.96 µs | 610 MiB/s |
| b1_split/parse_only/simd_json/number_heavy/10KB | 15.26 µs | 651 MiB/s |
| b1_split/parse_only/simd_json/number_heavy/10MB | 22.35 ms | 447 MiB/s |
| b1_split/parse_only/simd_json/number_heavy/1KB | 1.46 µs | 507 MiB/s |
| b1_split/parse_only/simd_json/number_heavy/1MB | 1.90 ms | 526 MiB/s |
| b1_split/parse_only/simd_json/string_escape_dense/100KB | 77.19 µs | 1272 MiB/s |
| b1_split/parse_only/simd_json/string_escape_dense/10KB | 7.95 µs | 1259 MiB/s |
| b1_split/parse_only/simd_json/string_escape_dense/10MB | 12.38 ms | 808 MiB/s |
| b1_split/parse_only/simd_json/string_escape_dense/1KB | 1.04 µs | 932 MiB/s |
| b1_split/parse_only/simd_json/string_escape_dense/1MB | 950.28 µs | 1052 MiB/s |
| b1_split/parse_only/simd_json/string_escape_free/100KB | 33.61 µs | 2906 MiB/s |
| b1_split/parse_only/simd_json/string_escape_free/10KB | 3.33 µs | 2956 MiB/s |
| b1_split/parse_only/simd_json/string_escape_free/10MB | 4.52 ms | 2215 MiB/s |
| b1_split/parse_only/simd_json/string_escape_free/1KB | 610 ns | 1709 MiB/s |
| b1_split/parse_only/simd_json/string_escape_free/1MB | 402.13 µs | 2487 MiB/s |
| b1_split/parse_only/simd_json/wide_object/100KB | 233.15 µs | 426 MiB/s |
| b1_split/parse_only/simd_json/wide_object/10KB | 24.86 µs | 416 MiB/s |
| b1_split/parse_only/simd_json/wide_object/10MB | 29.51 ms | 339 MiB/s |
| b1_split/parse_only/simd_json/wide_object/1KB | 2.65 µs | 395 MiB/s |
| b1_split/parse_only/simd_json/wide_object/1MB | 2.68 ms | 374 MiB/s |
| b1_split/parse_only/sonic_rs/deeply_nested/100KB | 381.95 µs | 256 MiB/s |
| b1_split/parse_only/sonic_rs/deeply_nested/10KB | 39.50 µs | 251 MiB/s |
| b1_split/parse_only/sonic_rs/deeply_nested/10MB | 40.42 ms | 247 MiB/s |
| b1_split/parse_only/sonic_rs/deeply_nested/1KB | 3.80 µs | 242 MiB/s |
| b1_split/parse_only/sonic_rs/deeply_nested/1MB | 3.99 ms | 251 MiB/s |
| b1_split/parse_only/sonic_rs/entity_heavy/100KB | 74.65 µs | 1310 MiB/s |
| b1_split/parse_only/sonic_rs/entity_heavy/10KB | 7.30 µs | 1393 MiB/s |
| b1_split/parse_only/sonic_rs/entity_heavy/10MB | 7.69 ms | 1301 MiB/s |
| b1_split/parse_only/sonic_rs/entity_heavy/1KB | 780 ns | 1369 MiB/s |
| b1_split/parse_only/sonic_rs/entity_heavy/1MB | 761.70 µs | 1313 MiB/s |
| b1_split/parse_only/sonic_rs/list_heavy/100KB | 157.24 µs | 623 MiB/s |
| b1_split/parse_only/sonic_rs/list_heavy/10KB | 11.41 µs | 903 MiB/s |
| b1_split/parse_only/sonic_rs/list_heavy/10MB | 19.51 ms | 513 MiB/s |
| b1_split/parse_only/sonic_rs/list_heavy/1KB | 1.23 µs | 880 MiB/s |
| b1_split/parse_only/sonic_rs/list_heavy/1MB | 1.88 ms | 531 MiB/s |
| b1_split/parse_only/sonic_rs/number_heavy/100KB | 94.80 µs | 1036 MiB/s |
| b1_split/parse_only/sonic_rs/number_heavy/10KB | 8.92 µs | 1113 MiB/s |
| b1_split/parse_only/sonic_rs/number_heavy/10MB | 13.38 ms | 747 MiB/s |
| b1_split/parse_only/sonic_rs/number_heavy/1KB | 720 ns | 1027 MiB/s |
| b1_split/parse_only/sonic_rs/number_heavy/1MB | 1.28 ms | 781 MiB/s |
| b1_split/parse_only/sonic_rs/string_escape_dense/100KB | 121.95 µs | 805 MiB/s |
| b1_split/parse_only/sonic_rs/string_escape_dense/10KB | 12.06 µs | 830 MiB/s |
| b1_split/parse_only/sonic_rs/string_escape_dense/10MB | 19.44 ms | 514 MiB/s |
| b1_split/parse_only/sonic_rs/string_escape_dense/1KB | 1.19 µs | 814 MiB/s |
| b1_split/parse_only/sonic_rs/string_escape_dense/1MB | 1.75 ms | 570 MiB/s |
| b1_split/parse_only/sonic_rs/string_escape_free/100KB | 10.53 µs | 9276 MiB/s |
| b1_split/parse_only/sonic_rs/string_escape_free/10KB | 1.30 µs | 7545 MiB/s |
| b1_split/parse_only/sonic_rs/string_escape_free/10MB | 1.45 ms | 6917 MiB/s |
| b1_split/parse_only/sonic_rs/string_escape_free/1KB | 216 ns | 4816 MiB/s |
| b1_split/parse_only/sonic_rs/string_escape_free/1MB | 119.08 µs | 8398 MiB/s |
| b1_split/parse_only/sonic_rs/wide_object/100KB | 113.96 µs | 871 MiB/s |
| b1_split/parse_only/sonic_rs/wide_object/10KB | 10.07 µs | 1027 MiB/s |
| b1_split/parse_only/sonic_rs/wide_object/10MB | 15.53 ms | 644 MiB/s |
| b1_split/parse_only/sonic_rs/wide_object/1KB | 1.12 µs | 936 MiB/s |
| b1_split/parse_only/sonic_rs/wide_object/1MB | 1.48 ms | 680 MiB/s |
| b1_split/serialize_only/apollo_json/deeply_nested/100KB | 222.03 µs | 441 MiB/s |
| b1_split/serialize_only/apollo_json/deeply_nested/10KB | 22.20 µs | 446 MiB/s |
| b1_split/serialize_only/apollo_json/deeply_nested/10MB | 27.86 ms | 359 MiB/s |
| b1_split/serialize_only/apollo_json/deeply_nested/1KB | 2.08 µs | 441 MiB/s |
| b1_split/serialize_only/apollo_json/deeply_nested/1MB | 2.42 ms | 414 MiB/s |
| b1_split/serialize_only/apollo_json/entity_heavy/100KB | 69.89 µs | 1399 MiB/s |
| b1_split/serialize_only/apollo_json/entity_heavy/10KB | 6.33 µs | 1606 MiB/s |
| b1_split/serialize_only/apollo_json/entity_heavy/10MB | 7.66 ms | 1305 MiB/s |
| b1_split/serialize_only/apollo_json/entity_heavy/1KB | 679 ns | 1572 MiB/s |
| b1_split/serialize_only/apollo_json/entity_heavy/1MB | 756.91 µs | 1322 MiB/s |
| b1_split/serialize_only/apollo_json/list_heavy/100KB | 130.71 µs | 750 MiB/s |
| b1_split/serialize_only/apollo_json/list_heavy/10KB | 10.07 µs | 1023 MiB/s |
| b1_split/serialize_only/apollo_json/list_heavy/10MB | 25.11 ms | 398 MiB/s |
| b1_split/serialize_only/apollo_json/list_heavy/1KB | 1.06 µs | 1019 MiB/s |
| b1_split/serialize_only/apollo_json/list_heavy/1MB | 2.36 ms | 424 MiB/s |
| b1_split/serialize_only/apollo_json/number_heavy/100KB | 72.02 µs | 1364 MiB/s |
| b1_split/serialize_only/apollo_json/number_heavy/10KB | 5.40 µs | 1838 MiB/s |
| b1_split/serialize_only/apollo_json/number_heavy/10MB | 12.24 ms | 817 MiB/s |
| b1_split/serialize_only/apollo_json/number_heavy/1KB | 490 ns | 1508 MiB/s |
| b1_split/serialize_only/apollo_json/number_heavy/1MB | 1.19 ms | 844 MiB/s |
| b1_split/serialize_only/apollo_json/string_escape_dense/100KB | 3.37 µs | 29145 MiB/s |
| b1_split/serialize_only/apollo_json/string_escape_dense/10KB | 325 ns | 30769 MiB/s |
| b1_split/serialize_only/apollo_json/string_escape_dense/10MB | 377.00 µs | 26526 MiB/s |
| b1_split/serialize_only/apollo_json/string_escape_dense/1KB | 94 ns | 10257 MiB/s |
| b1_split/serialize_only/apollo_json/string_escape_dense/1MB | 34.71 µs | 28809 MiB/s |
| b1_split/serialize_only/apollo_json/string_escape_free/100KB | 5.21 µs | 18746 MiB/s |
| b1_split/serialize_only/apollo_json/string_escape_free/10KB | 575 ns | 17102 MiB/s |
| b1_split/serialize_only/apollo_json/string_escape_free/10MB | 841.87 µs | 11878 MiB/s |
| b1_split/serialize_only/apollo_json/string_escape_free/1KB | 121 ns | 8615 MiB/s |
| b1_split/serialize_only/apollo_json/string_escape_free/1MB | 60.09 µs | 16642 MiB/s |
| b1_split/serialize_only/apollo_json/wide_object/100KB | 93.98 µs | 1056 MiB/s |
| b1_split/serialize_only/apollo_json/wide_object/10KB | 7.96 µs | 1299 MiB/s |
| b1_split/serialize_only/apollo_json/wide_object/10MB | 12.06 ms | 829 MiB/s |
| b1_split/serialize_only/apollo_json/wide_object/1KB | 819 ns | 1280 MiB/s |
| b1_split/serialize_only/apollo_json/wide_object/1MB | 1.15 ms | 873 MiB/s |
| b1_split/serialize_only/serde_json_bytes/deeply_nested/100KB | 346.71 µs | 282 MiB/s |
| b1_split/serialize_only/serde_json_bytes/deeply_nested/10KB | 33.33 µs | 297 MiB/s |
| b1_split/serialize_only/serde_json_bytes/deeply_nested/10MB | 303.22 ms | 33 MiB/s |
| b1_split/serialize_only/serde_json_bytes/deeply_nested/1KB | 2.19 µs | 420 MiB/s |
| b1_split/serialize_only/serde_json_bytes/deeply_nested/1MB | 30.26 ms | 33 MiB/s |
| b1_split/serialize_only/serde_json_bytes/entity_heavy/100KB | 95.63 µs | 1022 MiB/s |
| b1_split/serialize_only/serde_json_bytes/entity_heavy/10KB | 10.10 µs | 1006 MiB/s |
| b1_split/serialize_only/serde_json_bytes/entity_heavy/10MB | 11.49 ms | 870 MiB/s |
| b1_split/serialize_only/serde_json_bytes/entity_heavy/1KB | 1.14 µs | 938 MiB/s |
| b1_split/serialize_only/serde_json_bytes/entity_heavy/1MB | 985.38 µs | 1015 MiB/s |
| b1_split/serialize_only/serde_json_bytes/list_heavy/100KB | 122.80 µs | 798 MiB/s |
| b1_split/serialize_only/serde_json_bytes/list_heavy/10KB | 11.86 µs | 868 MiB/s |
| b1_split/serialize_only/serde_json_bytes/list_heavy/10MB | 21.49 ms | 465 MiB/s |
| b1_split/serialize_only/serde_json_bytes/list_heavy/1KB | 1.42 µs | 762 MiB/s |
| b1_split/serialize_only/serde_json_bytes/list_heavy/1MB | 1.87 ms | 535 MiB/s |
| b1_split/serialize_only/serde_json_bytes/number_heavy/100KB | 109.85 µs | 894 MiB/s |
| b1_split/serialize_only/serde_json_bytes/number_heavy/10KB | 11.20 µs | 887 MiB/s |
| b1_split/serialize_only/serde_json_bytes/number_heavy/10MB | 15.92 ms | 628 MiB/s |
| b1_split/serialize_only/serde_json_bytes/number_heavy/1KB | 974 ns | 759 MiB/s |
| b1_split/serialize_only/serde_json_bytes/number_heavy/1MB | 1.41 ms | 711 MiB/s |
| b1_split/serialize_only/serde_json_bytes/string_escape_dense/100KB | 62.50 µs | 1571 MiB/s |
| b1_split/serialize_only/serde_json_bytes/string_escape_dense/10KB | 6.38 µs | 1568 MiB/s |
| b1_split/serialize_only/serde_json_bytes/string_escape_dense/10MB | 10.52 ms | 951 MiB/s |
| b1_split/serialize_only/serde_json_bytes/string_escape_dense/1KB | 703 ns | 1377 MiB/s |
| b1_split/serialize_only/serde_json_bytes/string_escape_dense/1MB | 917.98 µs | 1089 MiB/s |
| b1_split/serialize_only/serde_json_bytes/string_escape_free/100KB | 40.81 µs | 2393 MiB/s |
| b1_split/serialize_only/serde_json_bytes/string_escape_free/10KB | 4.50 µs | 2187 MiB/s |
| b1_split/serialize_only/serde_json_bytes/string_escape_free/10MB | 5.22 ms | 1917 MiB/s |
| b1_split/serialize_only/serde_json_bytes/string_escape_free/1KB | 654 ns | 1595 MiB/s |
| b1_split/serialize_only/serde_json_bytes/string_escape_free/1MB | 405.88 µs | 2464 MiB/s |
| b1_split/serialize_only/serde_json_bytes/wide_object/100KB | 127.76 µs | 777 MiB/s |
| b1_split/serialize_only/serde_json_bytes/wide_object/10KB | 12.16 µs | 851 MiB/s |
| b1_split/serialize_only/serde_json_bytes/wide_object/10MB | 16.31 ms | 613 MiB/s |
| b1_split/serialize_only/serde_json_bytes/wide_object/1KB | 1.31 µs | 801 MiB/s |
| b1_split/serialize_only/serde_json_bytes/wide_object/1MB | 1.47 ms | 681 MiB/s |
| b1_split/serialize_only/simd_json/deeply_nested/100KB | 235.82 µs | 415 MiB/s |
| b1_split/serialize_only/simd_json/deeply_nested/10KB | 25.61 µs | 386 MiB/s |
| b1_split/serialize_only/simd_json/deeply_nested/10MB | 27.79 ms | 360 MiB/s |
| b1_split/serialize_only/simd_json/deeply_nested/1KB | 1.99 µs | 461 MiB/s |
| b1_split/serialize_only/simd_json/deeply_nested/1MB | 2.37 ms | 422 MiB/s |
| b1_split/serialize_only/simd_json/entity_heavy/100KB | 103.68 µs | 943 MiB/s |
| b1_split/serialize_only/simd_json/entity_heavy/10KB | 10.10 µs | 1007 MiB/s |
| b1_split/serialize_only/simd_json/entity_heavy/10MB | 11.81 ms | 847 MiB/s |
| b1_split/serialize_only/simd_json/entity_heavy/1KB | 1.01 µs | 1052 MiB/s |
| b1_split/serialize_only/simd_json/entity_heavy/1MB | 1.08 ms | 930 MiB/s |
| b1_split/serialize_only/simd_json/list_heavy/100KB | 169.89 µs | 577 MiB/s |
| b1_split/serialize_only/simd_json/list_heavy/10KB | 14.06 µs | 733 MiB/s |
| b1_split/serialize_only/simd_json/list_heavy/10MB | 24.41 ms | 410 MiB/s |
| b1_split/serialize_only/simd_json/list_heavy/1KB | 1.51 µs | 715 MiB/s |
| b1_split/serialize_only/simd_json/list_heavy/1MB | 2.21 ms | 452 MiB/s |
| b1_split/serialize_only/simd_json/number_heavy/100KB | 110.08 µs | 893 MiB/s |
| b1_split/serialize_only/simd_json/number_heavy/10KB | 10.11 µs | 982 MiB/s |
| b1_split/serialize_only/simd_json/number_heavy/10MB | 17.79 ms | 562 MiB/s |
| b1_split/serialize_only/simd_json/number_heavy/1KB | 829 ns | 891 MiB/s |
| b1_split/serialize_only/simd_json/number_heavy/1MB | 1.57 ms | 636 MiB/s |
| b1_split/serialize_only/simd_json/string_escape_dense/100KB | 51.48 µs | 1906 MiB/s |
| b1_split/serialize_only/simd_json/string_escape_dense/10KB | 5.25 µs | 1904 MiB/s |
| b1_split/serialize_only/simd_json/string_escape_dense/10MB | 12.15 ms | 823 MiB/s |
| b1_split/serialize_only/simd_json/string_escape_dense/1KB | 512 ns | 1890 MiB/s |
| b1_split/serialize_only/simd_json/string_escape_dense/1MB | 984.84 µs | 1015 MiB/s |
| b1_split/serialize_only/simd_json/string_escape_free/100KB | 15.32 µs | 6377 MiB/s |
| b1_split/serialize_only/simd_json/string_escape_free/10KB | 1.73 µs | 5701 MiB/s |
| b1_split/serialize_only/simd_json/string_escape_free/10MB | 3.06 ms | 3272 MiB/s |
| b1_split/serialize_only/simd_json/string_escape_free/1KB | 193 ns | 5402 MiB/s |
| b1_split/serialize_only/simd_json/string_escape_free/1MB | 180.00 µs | 5556 MiB/s |
| b1_split/serialize_only/simd_json/wide_object/100KB | 159.43 µs | 623 MiB/s |
| b1_split/serialize_only/simd_json/wide_object/10KB | 14.66 µs | 705 MiB/s |
| b1_split/serialize_only/simd_json/wide_object/10MB | 19.97 ms | 501 MiB/s |
| b1_split/serialize_only/simd_json/wide_object/1KB | 1.38 µs | 758 MiB/s |
| b1_split/serialize_only/simd_json/wide_object/1MB | 1.86 ms | 541 MiB/s |
| b1_split/serialize_only/sonic_rs/deeply_nested/100KB | 355.53 µs | 275 MiB/s |
| b1_split/serialize_only/sonic_rs/deeply_nested/10KB | 35.83 µs | 276 MiB/s |
| b1_split/serialize_only/sonic_rs/deeply_nested/10MB | 38.95 ms | 257 MiB/s |
| b1_split/serialize_only/sonic_rs/deeply_nested/1KB | 3.52 µs | 261 MiB/s |
| b1_split/serialize_only/sonic_rs/deeply_nested/1MB | 3.53 ms | 284 MiB/s |
| b1_split/serialize_only/sonic_rs/entity_heavy/100KB | 93.04 µs | 1051 MiB/s |
| b1_split/serialize_only/sonic_rs/entity_heavy/10KB | 9.49 µs | 1072 MiB/s |
| b1_split/serialize_only/sonic_rs/entity_heavy/10MB | 10.60 ms | 943 MiB/s |
| b1_split/serialize_only/sonic_rs/entity_heavy/1KB | 1.07 µs | 997 MiB/s |
| b1_split/serialize_only/sonic_rs/entity_heavy/1MB | 991.18 µs | 1009 MiB/s |
| b1_split/serialize_only/sonic_rs/list_heavy/100KB | 170.94 µs | 573 MiB/s |
| b1_split/serialize_only/sonic_rs/list_heavy/10KB | 15.16 µs | 680 MiB/s |
| b1_split/serialize_only/sonic_rs/list_heavy/10MB | 20.29 ms | 493 MiB/s |
| b1_split/serialize_only/sonic_rs/list_heavy/1KB | 1.52 µs | 710 MiB/s |
| b1_split/serialize_only/sonic_rs/list_heavy/1MB | 1.87 ms | 536 MiB/s |
| b1_split/serialize_only/sonic_rs/number_heavy/100KB | 133.06 µs | 738 MiB/s |
| b1_split/serialize_only/sonic_rs/number_heavy/10KB | 12.56 µs | 791 MiB/s |
| b1_split/serialize_only/sonic_rs/number_heavy/10MB | 17.02 ms | 587 MiB/s |
| b1_split/serialize_only/sonic_rs/number_heavy/1KB | 1.02 µs | 725 MiB/s |
| b1_split/serialize_only/sonic_rs/number_heavy/1MB | 1.56 ms | 642 MiB/s |
| b1_split/serialize_only/sonic_rs/string_escape_dense/100KB | 39.91 µs | 2459 MiB/s |
| b1_split/serialize_only/sonic_rs/string_escape_dense/10KB | 4.18 µs | 2394 MiB/s |
| b1_split/serialize_only/sonic_rs/string_escape_dense/10MB | 6.91 ms | 1448 MiB/s |
| b1_split/serialize_only/sonic_rs/string_escape_dense/1KB | 443 ns | 2186 MiB/s |
| b1_split/serialize_only/sonic_rs/string_escape_dense/1MB | 474.56 µs | 2107 MiB/s |
| b1_split/serialize_only/sonic_rs/string_escape_free/100KB | 9.93 µs | 9835 MiB/s |
| b1_split/serialize_only/sonic_rs/string_escape_free/10KB | 1.34 µs | 7363 MiB/s |
| b1_split/serialize_only/sonic_rs/string_escape_free/10MB | 2.01 ms | 4985 MiB/s |
| b1_split/serialize_only/sonic_rs/string_escape_free/1KB | 272 ns | 3836 MiB/s |
| b1_split/serialize_only/sonic_rs/string_escape_free/1MB | 109.44 µs | 9138 MiB/s |
| b1_split/serialize_only/sonic_rs/wide_object/100KB | 149.81 µs | 663 MiB/s |
| b1_split/serialize_only/sonic_rs/wide_object/10KB | 15.64 µs | 661 MiB/s |
| b1_split/serialize_only/sonic_rs/wide_object/10MB | 16.14 ms | 620 MiB/s |
| b1_split/serialize_only/sonic_rs/wide_object/1KB | 1.64 µs | 638 MiB/s |
| b1_split/serialize_only/sonic_rs/wide_object/1MB | 1.53 ms | 656 MiB/s |
| b2_merge/disjoint_siblings/apollo_json/100KB | 1.14 µs | 86100 MiB/s |
| b2_merge/disjoint_siblings/apollo_json/10KB | 1.16 µs | 8643 MiB/s |
| b2_merge/disjoint_siblings/apollo_json/10MB | 1.15 µs | 8663385 MiB/s |
| b2_merge/disjoint_siblings/apollo_json/1KB | 1.17 µs | 1004 MiB/s |
| b2_merge/disjoint_siblings/apollo_json/1MB | 1.23 µs | 812401 MiB/s |
| b2_merge/disjoint_siblings/serde_json_bytes/100KB | 985 ns | 99314 MiB/s |
| b2_merge/disjoint_siblings/serde_json_bytes/10KB | 884 ns | 11294 MiB/s |
| b2_merge/disjoint_siblings/serde_json_bytes/10MB | 5.53 µs | 1808631 MiB/s |
| b2_merge/disjoint_siblings/serde_json_bytes/1KB | 790 ns | 1489 MiB/s |
| b2_merge/disjoint_siblings/serde_json_bytes/1MB | 1.53 µs | 653495 MiB/s |
| b2_merge/disjoint_siblings/simd_json/100KB | 925 ns | 105770 MiB/s |
| b2_merge/disjoint_siblings/simd_json/10KB | 838 ns | 11926 MiB/s |
| b2_merge/disjoint_siblings/simd_json/10MB | 2.33 µs | 4285644 MiB/s |
| b2_merge/disjoint_siblings/simd_json/1KB | 699 ns | 1682 MiB/s |
| b2_merge/disjoint_siblings/simd_json/1MB | 1.19 µs | 840838 MiB/s |
| b2_merge/disjoint_siblings/sonic_rs/100KB | 1.85 µs | 52892 MiB/s |
| b2_merge/disjoint_siblings/sonic_rs/10KB | 1.86 µs | 5379 MiB/s |
| b2_merge/disjoint_siblings/sonic_rs/10MB | 1.83 µs | 5476669 MiB/s |
| b2_merge/disjoint_siblings/sonic_rs/1KB | 1.81 µs | 648 MiB/s |
| b2_merge/disjoint_siblings/sonic_rs/1MB | 1.82 µs | 550741 MiB/s |
| b2_merge/overlapping_entities/apollo_json/100KB | 187.07 µs | 471 MiB/s |
| b2_merge/overlapping_entities/apollo_json/10KB | 19.26 µs | 467 MiB/s |
| b2_merge/overlapping_entities/apollo_json/10MB | 26.40 ms | 341 MiB/s |
| b2_merge/overlapping_entities/apollo_json/1KB | 3.39 µs | 378 MiB/s |
| b2_merge/overlapping_entities/apollo_json/1MB | 1.87 ms | 481 MiB/s |
| b2_merge/overlapping_entities/serde_json_bytes/100KB | 169.60 µs | 520 MiB/s |
| b2_merge/overlapping_entities/serde_json_bytes/10KB | 16.81 µs | 535 MiB/s |
| b2_merge/overlapping_entities/serde_json_bytes/10MB | 27.09 ms | 333 MiB/s |
| b2_merge/overlapping_entities/serde_json_bytes/1KB | 2.55 µs | 502 MiB/s |
| b2_merge/overlapping_entities/serde_json_bytes/1MB | 1.84 ms | 490 MiB/s |
| b2_merge/overlapping_entities/simd_json/100KB | 204.57 µs | 431 MiB/s |
| b2_merge/overlapping_entities/simd_json/10KB | 20.49 µs | 439 MiB/s |
| b2_merge/overlapping_entities/simd_json/10MB | 21.82 ms | 413 MiB/s |
| b2_merge/overlapping_entities/simd_json/1KB | 3.11 µs | 412 MiB/s |
| b2_merge/overlapping_entities/simd_json/1MB | 2.07 ms | 435 MiB/s |
| b2_merge/overlapping_entities/sonic_rs/100KB | 477.32 µs | 185 MiB/s |
| b2_merge/overlapping_entities/sonic_rs/10KB | 49.95 µs | 180 MiB/s |
| b2_merge/overlapping_entities/sonic_rs/10MB | 56.47 ms | 160 MiB/s |
| b2_merge/overlapping_entities/sonic_rs/1KB | 7.89 µs | 162 MiB/s |
| b2_merge/overlapping_entities/sonic_rs/1MB | 4.92 ms | 183 MiB/s |
| b2_merge/repeated_subtree/apollo_json/100KB | 113.30 µs | 901 MiB/s |
| b2_merge/repeated_subtree/apollo_json/10KB | 14.57 µs | 779 MiB/s |
| b2_merge/repeated_subtree/apollo_json/10MB | 11.46 ms | 873 MiB/s |
| b2_merge/repeated_subtree/apollo_json/1KB | 2.41 µs | 519 MiB/s |
| b2_merge/repeated_subtree/apollo_json/1MB | 1.02 ms | 984 MiB/s |
| b2_merge/repeated_subtree/serde_json_bytes/100KB | 142.82 µs | 715 MiB/s |
| b2_merge/repeated_subtree/serde_json_bytes/10KB | 16.90 µs | 672 MiB/s |
| b2_merge/repeated_subtree/serde_json_bytes/10MB | 14.56 ms | 687 MiB/s |
| b2_merge/repeated_subtree/serde_json_bytes/1KB | 2.11 µs | 593 MiB/s |
| b2_merge/repeated_subtree/serde_json_bytes/1MB | 1.41 ms | 715 MiB/s |
| b2_merge/repeated_subtree/simd_json/100KB | 190.63 µs | 536 MiB/s |
| b2_merge/repeated_subtree/simd_json/10KB | 21.08 µs | 538 MiB/s |
| b2_merge/repeated_subtree/simd_json/10MB | 18.87 ms | 530 MiB/s |
| b2_merge/repeated_subtree/simd_json/1KB | 2.44 µs | 513 MiB/s |
| b2_merge/repeated_subtree/simd_json/1MB | 1.84 ms | 547 MiB/s |
| b2_merge/repeated_subtree/sonic_rs/100KB | 434.02 µs | 235 MiB/s |
| b2_merge/repeated_subtree/sonic_rs/10KB | 50.31 µs | 226 MiB/s |
| b2_merge/repeated_subtree/sonic_rs/10MB | 40.38 ms | 248 MiB/s |
| b2_merge/repeated_subtree/sonic_rs/1KB | 6.81 µs | 184 MiB/s |
| b2_merge/repeated_subtree/sonic_rs/1MB | 4.07 ms | 247 MiB/s |
| b3_sparse_access/read_modify/apollo_json/deeply_nested/100KB | 24.42 µs | - |
| b3_sparse_access/read_modify/apollo_json/deeply_nested/10KB | 23.92 µs | - |
| b3_sparse_access/read_modify/apollo_json/deeply_nested/10MB | 82.55 µs | - |
| b3_sparse_access/read_modify/apollo_json/deeply_nested/1KB | 8.66 µs | - |
| b3_sparse_access/read_modify/apollo_json/deeply_nested/1MB | 30.26 µs | - |
| b3_sparse_access/read_modify/apollo_json/entity_heavy/100KB | 2.68 µs | - |
| b3_sparse_access/read_modify/apollo_json/entity_heavy/10KB | 1.84 µs | - |
| b3_sparse_access/read_modify/apollo_json/entity_heavy/10MB | 70.38 µs | - |
| b3_sparse_access/read_modify/apollo_json/entity_heavy/1KB | 1.72 µs | - |
| b3_sparse_access/read_modify/apollo_json/entity_heavy/1MB | 10.03 µs | - |
| b3_sparse_access/read_modify/apollo_json/list_heavy/100KB | 2.12 µs | - |
| b3_sparse_access/read_modify/apollo_json/list_heavy/10KB | 1.43 µs | - |
| b3_sparse_access/read_modify/apollo_json/list_heavy/10MB | 51.61 µs | - |
| b3_sparse_access/read_modify/apollo_json/list_heavy/1KB | 1.25 µs | - |
| b3_sparse_access/read_modify/apollo_json/list_heavy/1MB | 6.66 µs | - |
| b3_sparse_access/read_modify/apollo_json/number_heavy/100KB | 1.84 µs | - |
| b3_sparse_access/read_modify/apollo_json/number_heavy/10KB | 1.24 µs | - |
| b3_sparse_access/read_modify/apollo_json/number_heavy/10MB | 49.52 µs | - |
| b3_sparse_access/read_modify/apollo_json/number_heavy/1KB | 1.18 µs | - |
| b3_sparse_access/read_modify/apollo_json/number_heavy/1MB | 6.62 µs | - |
| b3_sparse_access/read_modify/apollo_json/string_escape_dense/100KB | 5.36 µs | - |
| b3_sparse_access/read_modify/apollo_json/string_escape_dense/10KB | 3.94 µs | - |
| b3_sparse_access/read_modify/apollo_json/string_escape_dense/10MB | 63.53 µs | - |
| b3_sparse_access/read_modify/apollo_json/string_escape_dense/1KB | 1.72 µs | - |
| b3_sparse_access/read_modify/apollo_json/string_escape_dense/1MB | 11.37 µs | - |
| b3_sparse_access/read_modify/apollo_json/string_escape_free/100KB | 3.36 µs | - |
| b3_sparse_access/read_modify/apollo_json/string_escape_free/10KB | 1.37 µs | - |
| b3_sparse_access/read_modify/apollo_json/string_escape_free/10MB | 185.02 µs | - |
| b3_sparse_access/read_modify/apollo_json/string_escape_free/1KB | 1.04 µs | - |
| b3_sparse_access/read_modify/apollo_json/string_escape_free/1MB | 20.65 µs | - |
| b3_sparse_access/read_modify/apollo_json/wide_object/100KB | 8.59 µs | - |
| b3_sparse_access/read_modify/apollo_json/wide_object/10KB | 8.50 µs | - |
| b3_sparse_access/read_modify/apollo_json/wide_object/10MB | 14.63 µs | - |
| b3_sparse_access/read_modify/apollo_json/wide_object/1KB | 1.92 µs | - |
| b3_sparse_access/read_modify/apollo_json/wide_object/1MB | 9.38 µs | - |
| b3_sparse_access/read_modify/serde_json_bytes/deeply_nested/100KB | 8.86 µs | - |
| b3_sparse_access/read_modify/serde_json_bytes/deeply_nested/10KB | 6.52 µs | - |
| b3_sparse_access/read_modify/serde_json_bytes/deeply_nested/10MB | 19.23 µs | - |
| b3_sparse_access/read_modify/serde_json_bytes/deeply_nested/1KB | 2.10 µs | - |
| b3_sparse_access/read_modify/serde_json_bytes/deeply_nested/1MB | 17.65 µs | - |
| b3_sparse_access/read_modify/serde_json_bytes/entity_heavy/100KB | 564 ns | - |
| b3_sparse_access/read_modify/serde_json_bytes/entity_heavy/10KB | 505 ns | - |
| b3_sparse_access/read_modify/serde_json_bytes/entity_heavy/10MB | 1.59 µs | - |
| b3_sparse_access/read_modify/serde_json_bytes/entity_heavy/1KB | 477 ns | - |
| b3_sparse_access/read_modify/serde_json_bytes/entity_heavy/1MB | 582 ns | - |
| b3_sparse_access/read_modify/serde_json_bytes/list_heavy/100KB | 380 ns | - |
| b3_sparse_access/read_modify/serde_json_bytes/list_heavy/10KB | 326 ns | - |
| b3_sparse_access/read_modify/serde_json_bytes/list_heavy/10MB | 2.24 µs | - |
| b3_sparse_access/read_modify/serde_json_bytes/list_heavy/1KB | 296 ns | - |
| b3_sparse_access/read_modify/serde_json_bytes/list_heavy/1MB | 636 ns | - |
| b3_sparse_access/read_modify/serde_json_bytes/number_heavy/100KB | 376 ns | - |
| b3_sparse_access/read_modify/serde_json_bytes/number_heavy/10KB | 397 ns | - |
| b3_sparse_access/read_modify/serde_json_bytes/number_heavy/10MB | 2.14 µs | - |
| b3_sparse_access/read_modify/serde_json_bytes/number_heavy/1KB | 330 ns | - |
| b3_sparse_access/read_modify/serde_json_bytes/number_heavy/1MB | 466 ns | - |
| b3_sparse_access/read_modify/serde_json_bytes/string_escape_dense/100KB | 389 ns | - |
| b3_sparse_access/read_modify/serde_json_bytes/string_escape_dense/10KB | 346 ns | - |
| b3_sparse_access/read_modify/serde_json_bytes/string_escape_dense/10MB | 429 ns | - |
| b3_sparse_access/read_modify/serde_json_bytes/string_escape_dense/1KB | 142 ns | - |
| b3_sparse_access/read_modify/serde_json_bytes/string_escape_dense/1MB | 396 ns | - |
| b3_sparse_access/read_modify/serde_json_bytes/string_escape_free/100KB | 304 ns | - |
| b3_sparse_access/read_modify/serde_json_bytes/string_escape_free/10KB | 305 ns | - |
| b3_sparse_access/read_modify/serde_json_bytes/string_escape_free/10MB | 336 ns | - |
| b3_sparse_access/read_modify/serde_json_bytes/string_escape_free/1KB | 298 ns | - |
| b3_sparse_access/read_modify/serde_json_bytes/string_escape_free/1MB | 328 ns | - |
| b3_sparse_access/read_modify/serde_json_bytes/wide_object/100KB | 448 ns | - |
| b3_sparse_access/read_modify/serde_json_bytes/wide_object/10KB | 404 ns | - |
| b3_sparse_access/read_modify/serde_json_bytes/wide_object/10MB | 2.63 µs | - |
| b3_sparse_access/read_modify/serde_json_bytes/wide_object/1KB | 389 ns | - |
| b3_sparse_access/read_modify/serde_json_bytes/wide_object/1MB | 589 ns | - |
| b3_sparse_access/read_modify/simd_json/deeply_nested/100KB | 4.52 µs | - |
| b3_sparse_access/read_modify/simd_json/deeply_nested/10KB | 5.36 µs | - |
| b3_sparse_access/read_modify/simd_json/deeply_nested/10MB | 7.80 µs | - |
| b3_sparse_access/read_modify/simd_json/deeply_nested/1KB | 1.63 µs | - |
| b3_sparse_access/read_modify/simd_json/deeply_nested/1MB | 6.47 µs | - |
| b3_sparse_access/read_modify/simd_json/entity_heavy/100KB | 545 ns | - |
| b3_sparse_access/read_modify/simd_json/entity_heavy/10KB | 497 ns | - |
| b3_sparse_access/read_modify/simd_json/entity_heavy/10MB | 1.18 µs | - |
| b3_sparse_access/read_modify/simd_json/entity_heavy/1KB | 442 ns | - |
| b3_sparse_access/read_modify/simd_json/entity_heavy/1MB | 561 ns | - |
| b3_sparse_access/read_modify/simd_json/list_heavy/100KB | 438 ns | - |
| b3_sparse_access/read_modify/simd_json/list_heavy/10KB | 366 ns | - |
| b3_sparse_access/read_modify/simd_json/list_heavy/10MB | 1.40 µs | - |
| b3_sparse_access/read_modify/simd_json/list_heavy/1KB | 330 ns | - |
| b3_sparse_access/read_modify/simd_json/list_heavy/1MB | 561 ns | - |
| b3_sparse_access/read_modify/simd_json/number_heavy/100KB | 383 ns | - |
| b3_sparse_access/read_modify/simd_json/number_heavy/10KB | 370 ns | - |
| b3_sparse_access/read_modify/simd_json/number_heavy/10MB | 961 ns | - |
| b3_sparse_access/read_modify/simd_json/number_heavy/1KB | 350 ns | - |
| b3_sparse_access/read_modify/simd_json/number_heavy/1MB | 457 ns | - |
| b3_sparse_access/read_modify/simd_json/string_escape_dense/100KB | 412 ns | - |
| b3_sparse_access/read_modify/simd_json/string_escape_dense/10KB | 370 ns | - |
| b3_sparse_access/read_modify/simd_json/string_escape_dense/10MB | 619 ns | - |
| b3_sparse_access/read_modify/simd_json/string_escape_dense/1KB | 143 ns | - |
| b3_sparse_access/read_modify/simd_json/string_escape_dense/1MB | 467 ns | - |
| b3_sparse_access/read_modify/simd_json/string_escape_free/100KB | 367 ns | - |
| b3_sparse_access/read_modify/simd_json/string_escape_free/10KB | 324 ns | - |
| b3_sparse_access/read_modify/simd_json/string_escape_free/10MB | 748 ns | - |
| b3_sparse_access/read_modify/simd_json/string_escape_free/1KB | 321 ns | - |
| b3_sparse_access/read_modify/simd_json/string_escape_free/1MB | 411 ns | - |
| b3_sparse_access/read_modify/simd_json/wide_object/100KB | 478 ns | - |
| b3_sparse_access/read_modify/simd_json/wide_object/10KB | 448 ns | - |
| b3_sparse_access/read_modify/simd_json/wide_object/10MB | 2.85 µs | - |
| b3_sparse_access/read_modify/simd_json/wide_object/1KB | 380 ns | - |
| b3_sparse_access/read_modify/simd_json/wide_object/1MB | 544 ns | - |
| b3_sparse_access/read_modify/sonic_rs/deeply_nested/100KB | 32.56 µs | - |
| b3_sparse_access/read_modify/sonic_rs/deeply_nested/10KB | 31.57 µs | - |
| b3_sparse_access/read_modify/sonic_rs/deeply_nested/10MB | 128.59 µs | - |
| b3_sparse_access/read_modify/sonic_rs/deeply_nested/1KB | 12.74 µs | - |
| b3_sparse_access/read_modify/sonic_rs/deeply_nested/1MB | 41.80 µs | - |
| b3_sparse_access/read_modify/sonic_rs/entity_heavy/100KB | 2.38 µs | - |
| b3_sparse_access/read_modify/sonic_rs/entity_heavy/10KB | 1.31 µs | - |
| b3_sparse_access/read_modify/sonic_rs/entity_heavy/10MB | 120.09 µs | - |
| b3_sparse_access/read_modify/sonic_rs/entity_heavy/1KB | 1.15 µs | - |
| b3_sparse_access/read_modify/sonic_rs/entity_heavy/1MB | 13.20 µs | - |
| b3_sparse_access/read_modify/sonic_rs/list_heavy/100KB | 2.02 µs | - |
| b3_sparse_access/read_modify/sonic_rs/list_heavy/10KB | 1.12 µs | - |
| b3_sparse_access/read_modify/sonic_rs/list_heavy/10MB | 91.11 µs | - |
| b3_sparse_access/read_modify/sonic_rs/list_heavy/1KB | 919 ns | - |
| b3_sparse_access/read_modify/sonic_rs/list_heavy/1MB | 10.37 µs | - |
| b3_sparse_access/read_modify/sonic_rs/number_heavy/100KB | 1.75 µs | - |
| b3_sparse_access/read_modify/sonic_rs/number_heavy/10KB | 1.03 µs | - |
| b3_sparse_access/read_modify/sonic_rs/number_heavy/10MB | 84.86 µs | - |
| b3_sparse_access/read_modify/sonic_rs/number_heavy/1KB | 858 ns | - |
| b3_sparse_access/read_modify/sonic_rs/number_heavy/1MB | 9.42 µs | - |
| b3_sparse_access/read_modify/sonic_rs/string_escape_dense/100KB | 1.72 µs | - |
| b3_sparse_access/read_modify/sonic_rs/string_escape_dense/10KB | 799 ns | - |
| b3_sparse_access/read_modify/sonic_rs/string_escape_dense/10MB | 98.89 µs | - |
| b3_sparse_access/read_modify/sonic_rs/string_escape_dense/1KB | 337 ns | - |
| b3_sparse_access/read_modify/sonic_rs/string_escape_dense/1MB | 11.35 µs | - |
| b3_sparse_access/read_modify/sonic_rs/string_escape_free/100KB | 3.91 µs | - |
| b3_sparse_access/read_modify/sonic_rs/string_escape_free/10KB | 988 ns | - |
| b3_sparse_access/read_modify/sonic_rs/string_escape_free/10MB | 317.93 µs | - |
| b3_sparse_access/read_modify/sonic_rs/string_escape_free/1KB | 628 ns | - |
| b3_sparse_access/read_modify/sonic_rs/string_escape_free/1MB | 32.46 µs | - |
| b3_sparse_access/read_modify/sonic_rs/wide_object/100KB | 8.57 µs | - |
| b3_sparse_access/read_modify/sonic_rs/wide_object/10KB | 8.26 µs | - |
| b3_sparse_access/read_modify/sonic_rs/wide_object/10MB | 16.97 µs | - |
| b3_sparse_access/read_modify/sonic_rs/wide_object/1KB | 1.51 µs | - |
| b3_sparse_access/read_modify/sonic_rs/wide_object/1MB | 9.39 µs | - |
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
