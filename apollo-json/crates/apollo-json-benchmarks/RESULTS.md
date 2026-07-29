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
in this run is portable pure Rust without SIMD; its raw parse throughput
trails the SIMD stacks, while its serialize side emits untouched input spans
verbatim. B5 reports memory rather than time and is recorded in `MEMORY.md`.

| Benchmark | Median | Throughput |
|---|---|---|
| b1_pass_through/sparse_mutation/apollo_json/deeply_nested/100KB | 2.46 ms | 40 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/deeply_nested/10KB | 247.85 µs | 40 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/deeply_nested/10MB | 258.66 ms | 39 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/deeply_nested/1KB | 24.00 µs | 38 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/deeply_nested/1MB | 25.45 ms | 39 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/entity_heavy/100KB | 362.07 µs | 270 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/entity_heavy/10KB | 37.59 µs | 271 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/entity_heavy/10MB | 39.48 ms | 253 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/entity_heavy/1KB | 5.61 µs | 191 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/entity_heavy/1MB | 3.77 ms | 266 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/list_heavy/100KB | 427.17 µs | 229 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/list_heavy/10KB | 33.08 µs | 311 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/list_heavy/10MB | 61.99 ms | 161 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/list_heavy/1KB | 5.23 µs | 207 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/list_heavy/1MB | 5.78 ms | 173 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/number_heavy/100KB | 253.87 µs | 387 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/number_heavy/10KB | 21.82 µs | 455 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/number_heavy/10MB | 34.04 ms | 294 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/number_heavy/1KB | 2.58 µs | 286 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/number_heavy/1MB | 3.28 ms | 305 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/string_escape_dense/100KB | 90.76 µs | 1081 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/string_escape_dense/10KB | 13.18 µs | 759 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/string_escape_dense/10MB | 17.23 ms | 580 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/string_escape_dense/1KB | 3.34 µs | 290 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/string_escape_dense/1MB | 1.64 ms | 611 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/string_escape_free/100KB | 84.63 µs | 1154 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/string_escape_free/10KB | 10.27 µs | 958 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/string_escape_free/10MB | 9.13 ms | 1095 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/string_escape_free/1KB | 2.77 µs | 376 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/string_escape_free/1MB | 884.94 µs | 1130 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/wide_object/100KB | 553.13 µs | 179 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/wide_object/10KB | 58.27 µs | 178 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/wide_object/10MB | 62.90 ms | 159 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/wide_object/1KB | 8.39 µs | 125 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/wide_object/1MB | 5.95 ms | 169 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/deeply_nested/100KB | 2.51 ms | 39 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/deeply_nested/10KB | 248.48 µs | 40 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/deeply_nested/10MB | 883.13 ms | 11 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/deeply_nested/1KB | 21.75 µs | 42 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/deeply_nested/1MB | 78.93 ms | 13 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/entity_heavy/100KB | 464.18 µs | 211 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/entity_heavy/10KB | 49.79 µs | 204 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/entity_heavy/10MB | 49.61 ms | 202 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/entity_heavy/1KB | 5.48 µs | 195 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/entity_heavy/1MB | 4.74 ms | 211 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/list_heavy/100KB | 537.63 µs | 182 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/list_heavy/10KB | 45.70 µs | 225 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/list_heavy/10MB | 71.71 ms | 139 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/list_heavy/1KB | 5.25 µs | 206 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/list_heavy/1MB | 6.91 ms | 145 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/number_heavy/100KB | 345.73 µs | 284 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/number_heavy/10KB | 32.29 µs | 308 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/number_heavy/10MB | 42.90 ms | 233 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/number_heavy/1KB | 3.16 µs | 234 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/number_heavy/1MB | 3.94 ms | 254 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/string_escape_dense/100KB | 232.54 µs | 422 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/string_escape_dense/10KB | 18.65 µs | 536 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/string_escape_dense/10MB | 35.90 ms | 279 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/string_escape_dense/1KB | 2.02 µs | 480 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/string_escape_dense/1MB | 3.45 ms | 290 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/string_escape_free/100KB | 66.79 µs | 1462 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/string_escape_free/10KB | 7.72 µs | 1273 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/string_escape_free/10MB | 9.65 ms | 1036 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/string_escape_free/1KB | 1.36 µs | 768 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/string_escape_free/1MB | 737.53 µs | 1356 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/wide_object/100KB | 607.61 µs | 163 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/wide_object/10KB | 61.45 µs | 168 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/wide_object/10MB | 64.04 ms | 156 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/wide_object/1KB | 6.98 µs | 150 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/wide_object/1MB | 6.28 ms | 160 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/deeply_nested/100KB | 1.93 ms | 51 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/deeply_nested/10KB | 196.91 µs | 50 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/deeply_nested/10MB | 211.60 ms | 47 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/deeply_nested/1KB | 16.48 µs | 56 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/deeply_nested/1MB | 21.13 ms | 47 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/entity_heavy/100KB | 380.71 µs | 257 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/entity_heavy/10KB | 36.80 µs | 276 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/entity_heavy/10MB | 44.23 ms | 226 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/entity_heavy/1KB | 4.47 µs | 239 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/entity_heavy/1MB | 3.94 ms | 254 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/list_heavy/100KB | 446.15 µs | 220 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/list_heavy/10KB | 37.26 µs | 277 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/list_heavy/10MB | 61.77 ms | 162 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/list_heavy/1KB | 4.61 µs | 235 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/list_heavy/1MB | 5.73 ms | 174 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/number_heavy/100KB | 313.61 µs | 313 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/number_heavy/10KB | 28.51 µs | 348 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/number_heavy/10MB | 41.60 ms | 240 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/number_heavy/1KB | 2.86 µs | 258 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/number_heavy/1MB | 3.82 ms | 262 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/string_escape_dense/100KB | 133.54 µs | 735 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/string_escape_dense/10KB | 12.50 µs | 801 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/string_escape_dense/10MB | 25.46 ms | 393 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/string_escape_dense/1KB | 1.39 µs | 696 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/string_escape_dense/1MB | 2.24 ms | 446 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/string_escape_free/100KB | 57.93 µs | 1686 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/string_escape_free/10KB | 6.02 µs | 1634 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/string_escape_free/10MB | 8.70 ms | 1150 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/string_escape_free/1KB | 1.13 µs | 920 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/string_escape_free/1MB | 689.63 µs | 1450 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/wide_object/100KB | 511.49 µs | 194 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/wide_object/10KB | 52.75 µs | 196 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/wide_object/10MB | 62.15 ms | 161 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/wide_object/1KB | 6.16 µs | 170 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/wide_object/1MB | 5.60 ms | 179 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/deeply_nested/100KB | 2.74 ms | 36 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/deeply_nested/10KB | 275.30 µs | 36 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/deeply_nested/10MB | 317.44 ms | 32 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/deeply_nested/1KB | 24.40 µs | 38 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/deeply_nested/1MB | 29.96 ms | 33 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/entity_heavy/100KB | 168.37 µs | 581 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/entity_heavy/10KB | 19.25 µs | 528 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/entity_heavy/10MB | 18.33 ms | 545 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/entity_heavy/1KB | 3.58 µs | 298 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/entity_heavy/1MB | 1.74 ms | 576 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/list_heavy/100KB | 328.83 µs | 298 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/list_heavy/10KB | 29.09 µs | 354 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/list_heavy/10MB | 40.21 ms | 249 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/list_heavy/1KB | 4.68 µs | 231 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/list_heavy/1MB | 3.81 ms | 263 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/number_heavy/100KB | 388.78 µs | 253 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/number_heavy/10KB | 38.23 µs | 260 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/number_heavy/10MB | 48.34 ms | 207 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/number_heavy/1KB | 3.48 µs | 213 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/number_heavy/1MB | 4.52 ms | 221 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/string_escape_dense/100KB | 163.82 µs | 599 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/string_escape_dense/10KB | 16.68 µs | 600 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/string_escape_dense/10MB | 26.06 ms | 384 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/string_escape_dense/1KB | 2.03 µs | 477 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/string_escape_dense/1MB | 2.40 ms | 417 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/string_escape_free/100KB | 27.32 µs | 3575 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/string_escape_free/10KB | 3.75 µs | 2620 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/string_escape_free/10MB | 5.61 ms | 1782 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/string_escape_free/1KB | 1.33 µs | 782 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/string_escape_free/1MB | 291.88 µs | 3426 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/wide_object/100KB | 278.52 µs | 356 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/wide_object/10KB | 37.81 µs | 274 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/wide_object/10MB | 32.37 ms | 309 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/wide_object/1KB | 5.13 µs | 204 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/wide_object/1MB | 3.04 ms | 330 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/deeply_nested/100KB | 2.03 ms | 48 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/deeply_nested/10KB | 204.98 µs | 48 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/deeply_nested/10MB | 208.74 ms | 48 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/deeply_nested/1KB | 19.40 µs | 47 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/deeply_nested/1MB | 21.24 ms | 47 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/entity_heavy/100KB | 358.33 µs | 273 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/entity_heavy/10KB | 35.79 µs | 284 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/entity_heavy/10MB | 37.48 ms | 267 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/entity_heavy/1KB | 3.87 µs | 276 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/entity_heavy/1MB | 3.72 ms | 269 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/list_heavy/100KB | 508.34 µs | 193 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/list_heavy/10KB | 32.08 µs | 321 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/list_heavy/10MB | 61.53 ms | 163 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/list_heavy/1KB | 3.53 µs | 306 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/list_heavy/1MB | 6.16 ms | 162 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/number_heavy/100KB | 234.77 µs | 418 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/number_heavy/10KB | 18.62 µs | 534 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/number_heavy/10MB | 30.86 ms | 324 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/number_heavy/1KB | 1.86 µs | 397 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/number_heavy/1MB | 3.00 ms | 333 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/string_escape_dense/100KB | 92.61 µs | 1060 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/string_escape_dense/10KB | 8.65 µs | 1157 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/string_escape_dense/10MB | 17.10 ms | 585 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/string_escape_dense/1KB | 1.19 µs | 817 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/string_escape_dense/1MB | 1.62 ms | 615 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/string_escape_free/100KB | 84.73 µs | 1153 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/string_escape_free/10KB | 8.86 µs | 1110 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/string_escape_free/10MB | 9.19 ms | 1088 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/string_escape_free/1KB | 1.32 µs | 791 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/string_escape_free/1MB | 893.20 µs | 1120 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/wide_object/100KB | 564.88 µs | 176 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/wide_object/10KB | 56.52 µs | 183 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/wide_object/10MB | 62.34 ms | 160 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/wide_object/1KB | 6.08 µs | 172 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/wide_object/1MB | 6.10 ms | 165 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/deeply_nested/100KB | 2.30 ms | 43 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/deeply_nested/10KB | 230.74 µs | 43 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/deeply_nested/10MB | 608.42 ms | 16 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/deeply_nested/1KB | 20.68 µs | 44 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/deeply_nested/1MB | 57.68 ms | 17 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/entity_heavy/100KB | 459.05 µs | 213 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/entity_heavy/10KB | 46.47 µs | 219 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/entity_heavy/10MB | 48.03 ms | 208 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/entity_heavy/1KB | 4.98 µs | 215 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/entity_heavy/1MB | 4.69 ms | 213 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/list_heavy/100KB | 533.64 µs | 184 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/list_heavy/10KB | 44.57 µs | 231 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/list_heavy/10MB | 65.65 ms | 152 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/list_heavy/1KB | 4.73 µs | 229 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/list_heavy/1MB | 6.05 ms | 165 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/number_heavy/100KB | 336.04 µs | 292 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/number_heavy/10KB | 31.27 µs | 318 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/number_heavy/10MB | 40.76 ms | 245 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/number_heavy/1KB | 2.79 µs | 265 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/number_heavy/1MB | 3.76 ms | 266 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/string_escape_dense/100KB | 250.39 µs | 392 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/string_escape_dense/10KB | 19.22 µs | 521 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/string_escape_dense/10MB | 35.81 ms | 279 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/string_escape_dense/1KB | 2.33 µs | 415 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/string_escape_dense/1MB | 3.32 ms | 301 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/string_escape_free/100KB | 67.93 µs | 1438 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/string_escape_free/10KB | 8.01 µs | 1228 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/string_escape_free/10MB | 8.93 ms | 1119 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/string_escape_free/1KB | 1.20 µs | 872 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/string_escape_free/1MB | 716.85 µs | 1395 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/wide_object/100KB | 601.87 µs | 165 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/wide_object/10KB | 60.50 µs | 171 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/wide_object/10MB | 64.01 ms | 156 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/wide_object/1KB | 6.46 µs | 162 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/wide_object/1MB | 6.23 ms | 161 MiB/s |
| b1_pass_through/zero_mutation/simd_json/deeply_nested/100KB | 1.90 ms | 52 MiB/s |
| b1_pass_through/zero_mutation/simd_json/deeply_nested/10KB | 185.52 µs | 53 MiB/s |
| b1_pass_through/zero_mutation/simd_json/deeply_nested/10MB | 204.08 ms | 49 MiB/s |
| b1_pass_through/zero_mutation/simd_json/deeply_nested/1KB | 15.63 µs | 59 MiB/s |
| b1_pass_through/zero_mutation/simd_json/deeply_nested/1MB | 20.91 ms | 48 MiB/s |
| b1_pass_through/zero_mutation/simd_json/entity_heavy/100KB | 369.72 µs | 264 MiB/s |
| b1_pass_through/zero_mutation/simd_json/entity_heavy/10KB | 35.73 µs | 285 MiB/s |
| b1_pass_through/zero_mutation/simd_json/entity_heavy/10MB | 41.39 ms | 242 MiB/s |
| b1_pass_through/zero_mutation/simd_json/entity_heavy/1KB | 3.92 µs | 272 MiB/s |
| b1_pass_through/zero_mutation/simd_json/entity_heavy/1MB | 3.79 ms | 264 MiB/s |
| b1_pass_through/zero_mutation/simd_json/list_heavy/100KB | 453.02 µs | 216 MiB/s |
| b1_pass_through/zero_mutation/simd_json/list_heavy/10KB | 35.87 µs | 287 MiB/s |
| b1_pass_through/zero_mutation/simd_json/list_heavy/10MB | 58.05 ms | 172 MiB/s |
| b1_pass_through/zero_mutation/simd_json/list_heavy/1KB | 4.05 µs | 268 MiB/s |
| b1_pass_through/zero_mutation/simd_json/list_heavy/1MB | 5.52 ms | 181 MiB/s |
| b1_pass_through/zero_mutation/simd_json/number_heavy/100KB | 299.96 µs | 328 MiB/s |
| b1_pass_through/zero_mutation/simd_json/number_heavy/10KB | 27.61 µs | 360 MiB/s |
| b1_pass_through/zero_mutation/simd_json/number_heavy/10MB | 41.03 ms | 244 MiB/s |
| b1_pass_through/zero_mutation/simd_json/number_heavy/1KB | 2.55 µs | 290 MiB/s |
| b1_pass_through/zero_mutation/simd_json/number_heavy/1MB | 3.73 ms | 268 MiB/s |
| b1_pass_through/zero_mutation/simd_json/string_escape_dense/100KB | 135.17 µs | 726 MiB/s |
| b1_pass_through/zero_mutation/simd_json/string_escape_dense/10KB | 13.56 µs | 738 MiB/s |
| b1_pass_through/zero_mutation/simd_json/string_escape_dense/10MB | 25.65 ms | 390 MiB/s |
| b1_pass_through/zero_mutation/simd_json/string_escape_dense/1KB | 1.65 µs | 588 MiB/s |
| b1_pass_through/zero_mutation/simd_json/string_escape_dense/1MB | 2.23 ms | 449 MiB/s |
| b1_pass_through/zero_mutation/simd_json/string_escape_free/100KB | 57.23 µs | 1707 MiB/s |
| b1_pass_through/zero_mutation/simd_json/string_escape_free/10KB | 5.73 µs | 1717 MiB/s |
| b1_pass_through/zero_mutation/simd_json/string_escape_free/10MB | 8.84 ms | 1131 MiB/s |
| b1_pass_through/zero_mutation/simd_json/string_escape_free/1KB | 958 ns | 1088 MiB/s |
| b1_pass_through/zero_mutation/simd_json/string_escape_free/1MB | 684.75 µs | 1461 MiB/s |
| b1_pass_through/zero_mutation/simd_json/wide_object/100KB | 521.23 µs | 190 MiB/s |
| b1_pass_through/zero_mutation/simd_json/wide_object/10KB | 52.71 µs | 196 MiB/s |
| b1_pass_through/zero_mutation/simd_json/wide_object/10MB | 60.42 ms | 166 MiB/s |
| b1_pass_through/zero_mutation/simd_json/wide_object/1KB | 5.70 µs | 184 MiB/s |
| b1_pass_through/zero_mutation/simd_json/wide_object/1MB | 5.86 ms | 171 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/deeply_nested/100KB | 754.47 µs | 130 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/deeply_nested/10KB | 73.86 µs | 134 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/deeply_nested/10MB | 81.57 ms | 123 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/deeply_nested/1KB | 7.15 µs | 128 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/deeply_nested/1MB | 7.61 ms | 131 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/entity_heavy/100KB | 169.36 µs | 577 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/entity_heavy/10KB | 17.45 µs | 583 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/entity_heavy/10MB | 17.79 ms | 562 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/entity_heavy/1KB | 2.02 µs | 528 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/entity_heavy/1MB | 1.73 ms | 578 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/list_heavy/100KB | 319.47 µs | 307 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/list_heavy/10KB | 26.54 µs | 388 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/list_heavy/10MB | 39.51 ms | 253 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/list_heavy/1KB | 2.81 µs | 385 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/list_heavy/1MB | 3.78 ms | 265 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/number_heavy/100KB | 237.47 µs | 414 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/number_heavy/10KB | 21.71 µs | 457 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/number_heavy/10MB | 30.80 ms | 325 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/number_heavy/1KB | 1.82 µs | 406 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/number_heavy/1MB | 2.86 ms | 350 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/string_escape_dense/100KB | 158.94 µs | 618 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/string_escape_dense/10KB | 16.31 µs | 613 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/string_escape_dense/10MB | 25.62 ms | 390 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/string_escape_dense/1KB | 1.69 µs | 574 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/string_escape_dense/1MB | 2.33 ms | 430 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/string_escape_free/100KB | 22.11 µs | 4417 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/string_escape_free/10KB | 2.53 µs | 3891 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/string_escape_free/10MB | 3.58 ms | 2793 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/string_escape_free/1KB | 552 ns | 1889 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/string_escape_free/1MB | 234.37 µs | 4267 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/wide_object/100KB | 269.20 µs | 369 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/wide_object/10KB | 25.84 µs | 400 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/wide_object/10MB | 31.94 ms | 313 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/wide_object/1KB | 2.85 µs | 368 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/wide_object/1MB | 3.01 ms | 333 MiB/s |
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
