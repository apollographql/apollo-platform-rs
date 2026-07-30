# Benchmark results — recorded run with apollo-json

Regenerated, never hand-edited (see README.md → "Recording results").

## Host

- CPU: Apple M3 Max (aarch64, NEON)
- Memory: 36 GiB
- OS: macOS 26.5.2
- Toolchain: rustc 1.94.1
- Command: `cargo bench -p apollo-json-benchmarks` (default `RUSTFLAGS`; NEON needs no `target-cpu` flag)

Stacks measured: `apollo-json` 0.1.0, `serde_json_bytes` 0.2.5
(`preserve_order`), `sonic-rs` 0.5, `simd-json` 0.17. apollo-json scans
string content with NEON on aarch64 (portable fallback elsewhere); the rest
of its parser is scalar Rust. `b1_split` separates the parse and serialize
sides. B2 measures each stack's native fold of all eight chunks into one
document. B5 reports memory rather than time and is recorded in `MEMORY.md`.

| Benchmark | Median | Throughput |
|---|---|---|
| b1_pass_through/sparse_mutation/apollo_json/deeply_nested/100KB | 1.19 ms | 82 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/deeply_nested/10KB | 119.95 µs | 83 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/deeply_nested/10MB | 128.56 ms | 78 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/deeply_nested/1KB | 13.58 µs | 68 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/deeply_nested/1MB | 12.62 ms | 79 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/entity_heavy/100KB | 201.75 µs | 485 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/entity_heavy/10KB | 22.32 µs | 455 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/entity_heavy/10MB | 22.14 ms | 452 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/entity_heavy/1KB | 4.57 µs | 234 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/entity_heavy/1MB | 2.06 ms | 486 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/list_heavy/100KB | 385.49 µs | 254 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/list_heavy/10KB | 25.72 µs | 401 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/list_heavy/10MB | 57.35 ms | 174 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/list_heavy/1KB | 5.05 µs | 214 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/list_heavy/1MB | 5.45 ms | 183 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/number_heavy/100KB | 249.67 µs | 394 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/number_heavy/10KB | 17.52 µs | 567 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/number_heavy/10MB | 32.68 ms | 306 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/number_heavy/1KB | 2.37 µs | 311 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/number_heavy/1MB | 3.03 ms | 331 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/string_escape_dense/100KB | 86.81 µs | 1131 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/string_escape_dense/10KB | 13.13 µs | 762 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/string_escape_dense/10MB | 13.78 ms | 726 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/string_escape_dense/1KB | 3.42 µs | 283 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/string_escape_dense/1MB | 1.07 ms | 933 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/string_escape_free/100KB | 21.68 µs | 4505 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/string_escape_free/10KB | 4.23 µs | 2322 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/string_escape_free/10MB | 2.86 ms | 3500 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/string_escape_free/1KB | 2.36 µs | 442 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/string_escape_free/1MB | 251.26 µs | 3980 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/wide_object/100KB | 480.94 µs | 206 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/wide_object/10KB | 49.14 µs | 210 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/wide_object/10MB | 52.43 ms | 191 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/wide_object/1KB | 9.72 µs | 108 MiB/s |
| b1_pass_through/sparse_mutation/apollo_json/wide_object/1MB | 5.07 ms | 198 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/deeply_nested/100KB | 2.51 ms | 39 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/deeply_nested/10KB | 246.64 µs | 40 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/deeply_nested/10MB | 863.65 ms | 12 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/deeply_nested/1KB | 21.54 µs | 43 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/deeply_nested/1MB | 72.59 ms | 14 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/entity_heavy/100KB | 466.40 µs | 210 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/entity_heavy/10KB | 47.17 µs | 216 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/entity_heavy/10MB | 50.02 ms | 200 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/entity_heavy/1KB | 5.41 µs | 197 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/entity_heavy/1MB | 4.72 ms | 212 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/list_heavy/100KB | 541.12 µs | 181 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/list_heavy/10KB | 45.24 µs | 228 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/list_heavy/10MB | 66.31 ms | 151 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/list_heavy/1KB | 5.33 µs | 203 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/list_heavy/1MB | 6.14 ms | 163 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/number_heavy/100KB | 339.34 µs | 290 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/number_heavy/10KB | 32.13 µs | 309 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/number_heavy/10MB | 43.44 ms | 230 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/number_heavy/1KB | 3.18 µs | 233 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/number_heavy/1MB | 3.87 ms | 259 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/string_escape_dense/100KB | 237.22 µs | 414 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/string_escape_dense/10KB | 18.19 µs | 550 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/string_escape_dense/10MB | 36.03 ms | 278 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/string_escape_dense/1KB | 1.95 µs | 497 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/string_escape_dense/1MB | 3.34 ms | 300 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/string_escape_free/100KB | 66.83 µs | 1461 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/string_escape_free/10KB | 7.77 µs | 1266 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/string_escape_free/10MB | 8.85 ms | 1130 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/string_escape_free/1KB | 1.35 µs | 773 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/string_escape_free/1MB | 730.61 µs | 1369 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/wide_object/100KB | 609.24 µs | 163 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/wide_object/10KB | 61.45 µs | 168 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/wide_object/10MB | 65.32 ms | 153 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/wide_object/1KB | 6.99 µs | 150 MiB/s |
| b1_pass_through/sparse_mutation/serde_json_bytes/wide_object/1MB | 6.33 ms | 159 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/deeply_nested/100KB | 1.84 ms | 53 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/deeply_nested/10KB | 187.38 µs | 53 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/deeply_nested/10MB | 208.26 ms | 48 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/deeply_nested/1KB | 16.18 µs | 57 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/deeply_nested/1MB | 19.84 ms | 50 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/entity_heavy/100KB | 367.33 µs | 266 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/entity_heavy/10KB | 35.97 µs | 283 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/entity_heavy/10MB | 40.34 ms | 248 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/entity_heavy/1KB | 4.31 µs | 248 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/entity_heavy/1MB | 3.80 ms | 263 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/list_heavy/100KB | 428.77 µs | 229 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/list_heavy/10KB | 36.09 µs | 285 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/list_heavy/10MB | 60.50 ms | 165 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/list_heavy/1KB | 4.51 µs | 240 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/list_heavy/1MB | 5.58 ms | 179 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/number_heavy/100KB | 302.11 µs | 325 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/number_heavy/10KB | 27.57 µs | 360 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/number_heavy/10MB | 41.17 ms | 243 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/number_heavy/1KB | 2.80 µs | 264 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/number_heavy/1MB | 3.72 ms | 269 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/string_escape_dense/100KB | 129.49 µs | 758 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/string_escape_dense/10KB | 12.37 µs | 809 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/string_escape_dense/10MB | 24.97 ms | 400 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/string_escape_dense/1KB | 1.38 µs | 702 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/string_escape_dense/1MB | 2.18 ms | 458 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/string_escape_free/100KB | 56.82 µs | 1719 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/string_escape_free/10KB | 5.92 µs | 1661 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/string_escape_free/10MB | 8.19 ms | 1220 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/string_escape_free/1KB | 1.13 µs | 921 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/string_escape_free/1MB | 667.50 µs | 1498 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/wide_object/100KB | 495.21 µs | 200 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/wide_object/10KB | 51.87 µs | 199 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/wide_object/10MB | 59.26 ms | 169 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/wide_object/1KB | 6.08 µs | 172 MiB/s |
| b1_pass_through/sparse_mutation/simd_json/wide_object/1MB | 5.40 ms | 186 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/deeply_nested/100KB | 2.69 ms | 36 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/deeply_nested/10KB | 276.67 µs | 36 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/deeply_nested/10MB | 316.05 ms | 32 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/deeply_nested/1KB | 24.08 µs | 38 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/deeply_nested/1MB | 29.54 ms | 34 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/entity_heavy/100KB | 167.60 µs | 583 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/entity_heavy/10KB | 18.50 µs | 550 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/entity_heavy/10MB | 17.56 ms | 569 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/entity_heavy/1KB | 3.55 µs | 301 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/entity_heavy/1MB | 1.71 ms | 586 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/list_heavy/100KB | 338.93 µs | 289 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/list_heavy/10KB | 29.00 µs | 355 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/list_heavy/10MB | 39.83 ms | 251 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/list_heavy/1KB | 4.64 µs | 234 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/list_heavy/1MB | 3.78 ms | 264 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/number_heavy/100KB | 383.21 µs | 256 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/number_heavy/10KB | 37.00 µs | 268 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/number_heavy/10MB | 45.91 ms | 218 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/number_heavy/1KB | 3.43 µs | 216 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/number_heavy/1MB | 4.38 ms | 228 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/string_escape_dense/100KB | 160.54 µs | 611 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/string_escape_dense/10KB | 16.33 µs | 613 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/string_escape_dense/10MB | 26.34 ms | 380 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/string_escape_dense/1KB | 1.97 µs | 490 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/string_escape_dense/1MB | 2.28 ms | 439 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/string_escape_free/100KB | 27.33 µs | 3573 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/string_escape_free/10KB | 3.76 µs | 2616 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/string_escape_free/10MB | 3.53 ms | 2834 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/string_escape_free/1KB | 1.35 µs | 772 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/string_escape_free/1MB | 289.34 µs | 3456 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/wide_object/100KB | 276.57 µs | 359 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/wide_object/10KB | 37.70 µs | 274 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/wide_object/10MB | 31.69 ms | 316 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/wide_object/1KB | 5.14 µs | 204 MiB/s |
| b1_pass_through/sparse_mutation/sonic_rs/wide_object/1MB | 3.04 ms | 331 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/deeply_nested/100KB | 707.59 µs | 138 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/deeply_nested/10KB | 69.59 µs | 142 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/deeply_nested/10MB | 74.79 ms | 134 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/deeply_nested/1KB | 7.66 µs | 120 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/deeply_nested/1MB | 7.48 ms | 134 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/entity_heavy/100KB | 198.23 µs | 493 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/entity_heavy/10KB | 20.19 µs | 504 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/entity_heavy/10MB | 21.05 ms | 475 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/entity_heavy/1KB | 2.54 µs | 421 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/entity_heavy/1MB | 2.10 ms | 475 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/list_heavy/100KB | 376.16 µs | 261 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/list_heavy/10KB | 23.95 µs | 430 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/list_heavy/10MB | 55.97 ms | 179 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/list_heavy/1KB | 3.04 µs | 356 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/list_heavy/1MB | 5.47 ms | 183 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/number_heavy/100KB | 192.94 µs | 509 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/number_heavy/10KB | 13.59 µs | 731 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/number_heavy/10MB | 27.97 ms | 358 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/number_heavy/1KB | 1.54 µs | 479 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/number_heavy/1MB | 2.69 ms | 371 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/string_escape_dense/100KB | 80.45 µs | 1220 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/string_escape_dense/10KB | 8.28 µs | 1209 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/string_escape_dense/10MB | 13.87 ms | 721 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/string_escape_dense/1KB | 1.07 µs | 909 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/string_escape_dense/1MB | 1.11 ms | 901 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/string_escape_free/100KB | 18.88 µs | 5173 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/string_escape_free/10KB | 2.40 µs | 4106 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/string_escape_free/10MB | 2.91 ms | 3441 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/string_escape_free/1KB | 548 ns | 1903 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/string_escape_free/1MB | 239.89 µs | 4169 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/wide_object/100KB | 477.43 µs | 208 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/wide_object/10KB | 45.57 µs | 227 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/wide_object/10MB | 50.64 ms | 197 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/wide_object/1KB | 6.88 µs | 152 MiB/s |
| b1_pass_through/zero_mutation/apollo_json/wide_object/1MB | 5.05 ms | 199 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/deeply_nested/100KB | 2.33 ms | 42 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/deeply_nested/10KB | 231.66 µs | 43 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/deeply_nested/10MB | 614.77 ms | 16 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/deeply_nested/1KB | 20.84 µs | 44 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/deeply_nested/1MB | 63.80 ms | 16 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/entity_heavy/100KB | 464.23 µs | 211 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/entity_heavy/10KB | 47.29 µs | 215 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/entity_heavy/10MB | 51.29 ms | 195 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/entity_heavy/1KB | 5.12 µs | 209 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/entity_heavy/1MB | 4.91 ms | 204 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/list_heavy/100KB | 538.10 µs | 182 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/list_heavy/10KB | 44.76 µs | 230 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/list_heavy/10MB | 64.87 ms | 154 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/list_heavy/1KB | 4.82 µs | 224 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/list_heavy/1MB | 6.23 ms | 161 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/number_heavy/100KB | 338.12 µs | 291 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/number_heavy/10KB | 31.27 µs | 318 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/number_heavy/10MB | 40.38 ms | 248 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/number_heavy/1KB | 2.82 µs | 262 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/number_heavy/1MB | 3.78 ms | 265 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/string_escape_dense/100KB | 265.11 µs | 370 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/string_escape_dense/10KB | 19.25 µs | 520 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/string_escape_dense/10MB | 35.36 ms | 283 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/string_escape_dense/1KB | 2.34 µs | 414 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/string_escape_dense/1MB | 3.37 ms | 297 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/string_escape_free/100KB | 68.35 µs | 1429 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/string_escape_free/10KB | 7.56 µs | 1302 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/string_escape_free/10MB | 8.85 ms | 1130 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/string_escape_free/1KB | 1.21 µs | 864 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/string_escape_free/1MB | 712.88 µs | 1403 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/wide_object/100KB | 604.47 µs | 164 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/wide_object/10KB | 60.71 µs | 170 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/wide_object/10MB | 65.90 ms | 152 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/wide_object/1KB | 6.58 µs | 159 MiB/s |
| b1_pass_through/zero_mutation/serde_json_bytes/wide_object/1MB | 6.45 ms | 156 MiB/s |
| b1_pass_through/zero_mutation/simd_json/deeply_nested/100KB | 1.79 ms | 55 MiB/s |
| b1_pass_through/zero_mutation/simd_json/deeply_nested/10KB | 181.66 µs | 54 MiB/s |
| b1_pass_through/zero_mutation/simd_json/deeply_nested/10MB | 195.18 ms | 51 MiB/s |
| b1_pass_through/zero_mutation/simd_json/deeply_nested/1KB | 15.83 µs | 58 MiB/s |
| b1_pass_through/zero_mutation/simd_json/deeply_nested/1MB | 18.66 ms | 54 MiB/s |
| b1_pass_through/zero_mutation/simd_json/entity_heavy/100KB | 371.83 µs | 263 MiB/s |
| b1_pass_through/zero_mutation/simd_json/entity_heavy/10KB | 35.69 µs | 285 MiB/s |
| b1_pass_through/zero_mutation/simd_json/entity_heavy/10MB | 41.91 ms | 239 MiB/s |
| b1_pass_through/zero_mutation/simd_json/entity_heavy/1KB | 3.92 µs | 272 MiB/s |
| b1_pass_through/zero_mutation/simd_json/entity_heavy/1MB | 3.82 ms | 262 MiB/s |
| b1_pass_through/zero_mutation/simd_json/list_heavy/100KB | 423.52 µs | 231 MiB/s |
| b1_pass_through/zero_mutation/simd_json/list_heavy/10KB | 35.72 µs | 288 MiB/s |
| b1_pass_through/zero_mutation/simd_json/list_heavy/10MB | 59.27 ms | 169 MiB/s |
| b1_pass_through/zero_mutation/simd_json/list_heavy/1KB | 4.03 µs | 269 MiB/s |
| b1_pass_through/zero_mutation/simd_json/list_heavy/1MB | 5.46 ms | 183 MiB/s |
| b1_pass_through/zero_mutation/simd_json/number_heavy/100KB | 300.40 µs | 327 MiB/s |
| b1_pass_through/zero_mutation/simd_json/number_heavy/10KB | 26.92 µs | 369 MiB/s |
| b1_pass_through/zero_mutation/simd_json/number_heavy/10MB | 41.01 ms | 244 MiB/s |
| b1_pass_through/zero_mutation/simd_json/number_heavy/1KB | 2.50 µs | 296 MiB/s |
| b1_pass_through/zero_mutation/simd_json/number_heavy/1MB | 3.77 ms | 266 MiB/s |
| b1_pass_through/zero_mutation/simd_json/string_escape_dense/100KB | 133.11 µs | 737 MiB/s |
| b1_pass_through/zero_mutation/simd_json/string_escape_dense/10KB | 13.65 µs | 733 MiB/s |
| b1_pass_through/zero_mutation/simd_json/string_escape_dense/10MB | 24.92 ms | 401 MiB/s |
| b1_pass_through/zero_mutation/simd_json/string_escape_dense/1KB | 1.65 µs | 586 MiB/s |
| b1_pass_through/zero_mutation/simd_json/string_escape_dense/1MB | 2.15 ms | 464 MiB/s |
| b1_pass_through/zero_mutation/simd_json/string_escape_free/100KB | 56.59 µs | 1726 MiB/s |
| b1_pass_through/zero_mutation/simd_json/string_escape_free/10KB | 5.72 µs | 1719 MiB/s |
| b1_pass_through/zero_mutation/simd_json/string_escape_free/10MB | 8.39 ms | 1191 MiB/s |
| b1_pass_through/zero_mutation/simd_json/string_escape_free/1KB | 967 ns | 1078 MiB/s |
| b1_pass_through/zero_mutation/simd_json/string_escape_free/1MB | 680.33 µs | 1470 MiB/s |
| b1_pass_through/zero_mutation/simd_json/wide_object/100KB | 490.16 µs | 203 MiB/s |
| b1_pass_through/zero_mutation/simd_json/wide_object/10KB | 50.71 µs | 204 MiB/s |
| b1_pass_through/zero_mutation/simd_json/wide_object/10MB | 60.62 ms | 165 MiB/s |
| b1_pass_through/zero_mutation/simd_json/wide_object/1KB | 5.58 µs | 188 MiB/s |
| b1_pass_through/zero_mutation/simd_json/wide_object/1MB | 5.44 ms | 185 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/deeply_nested/100KB | 739.50 µs | 132 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/deeply_nested/10KB | 74.11 µs | 134 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/deeply_nested/10MB | 78.03 ms | 128 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/deeply_nested/1KB | 7.13 µs | 129 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/deeply_nested/1MB | 7.48 ms | 134 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/entity_heavy/100KB | 168.61 µs | 580 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/entity_heavy/10KB | 16.82 µs | 604 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/entity_heavy/10MB | 17.61 ms | 568 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/entity_heavy/1KB | 2.06 µs | 519 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/entity_heavy/1MB | 1.68 ms | 594 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/list_heavy/100KB | 321.86 µs | 304 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/list_heavy/10KB | 26.51 µs | 389 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/list_heavy/10MB | 39.18 ms | 255 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/list_heavy/1KB | 2.86 µs | 379 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/list_heavy/1MB | 3.76 ms | 266 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/number_heavy/100KB | 232.24 µs | 423 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/number_heavy/10KB | 21.71 µs | 458 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/number_heavy/10MB | 29.96 ms | 334 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/number_heavy/1KB | 1.82 µs | 405 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/number_heavy/1MB | 2.86 ms | 350 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/string_escape_dense/100KB | 160.41 µs | 612 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/string_escape_dense/10KB | 16.31 µs | 613 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/string_escape_dense/10MB | 26.93 ms | 371 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/string_escape_dense/1KB | 1.69 µs | 572 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/string_escape_dense/1MB | 2.35 ms | 425 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/string_escape_free/100KB | 21.95 µs | 4449 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/string_escape_free/10KB | 2.57 µs | 3830 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/string_escape_free/10MB | 3.38 ms | 2960 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/string_escape_free/1KB | 530 ns | 1966 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/string_escape_free/1MB | 234.83 µs | 4259 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/wide_object/100KB | 265.11 µs | 374 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/wide_object/10KB | 25.80 µs | 401 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/wide_object/10MB | 31.44 ms | 318 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/wide_object/1KB | 2.83 µs | 370 MiB/s |
| b1_pass_through/zero_mutation/sonic_rs/wide_object/1MB | 3.09 ms | 325 MiB/s |
| b1_split/parse_only/apollo_json/deeply_nested/100KB | 455.61 µs | 215 MiB/s |
| b1_split/parse_only/apollo_json/deeply_nested/10KB | 45.09 µs | 220 MiB/s |
| b1_split/parse_only/apollo_json/deeply_nested/10MB | 44.13 ms | 227 MiB/s |
| b1_split/parse_only/apollo_json/deeply_nested/1KB | 5.01 µs | 183 MiB/s |
| b1_split/parse_only/apollo_json/deeply_nested/1MB | 4.40 ms | 227 MiB/s |
| b1_split/parse_only/apollo_json/entity_heavy/100KB | 129.65 µs | 754 MiB/s |
| b1_split/parse_only/apollo_json/entity_heavy/10KB | 13.71 µs | 742 MiB/s |
| b1_split/parse_only/apollo_json/entity_heavy/10MB | 12.73 ms | 786 MiB/s |
| b1_split/parse_only/apollo_json/entity_heavy/1KB | 1.69 µs | 632 MiB/s |
| b1_split/parse_only/apollo_json/entity_heavy/1MB | 1.23 ms | 811 MiB/s |
| b1_split/parse_only/apollo_json/list_heavy/100KB | 217.87 µs | 450 MiB/s |
| b1_split/parse_only/apollo_json/list_heavy/10KB | 13.78 µs | 748 MiB/s |
| b1_split/parse_only/apollo_json/list_heavy/10MB | 27.73 ms | 361 MiB/s |
| b1_split/parse_only/apollo_json/list_heavy/1KB | 1.87 µs | 580 MiB/s |
| b1_split/parse_only/apollo_json/list_heavy/1MB | 2.63 ms | 381 MiB/s |
| b1_split/parse_only/apollo_json/number_heavy/100KB | 92.24 µs | 1065 MiB/s |
| b1_split/parse_only/apollo_json/number_heavy/10KB | 7.96 µs | 1248 MiB/s |
| b1_split/parse_only/apollo_json/number_heavy/10MB | 12.91 ms | 775 MiB/s |
| b1_split/parse_only/apollo_json/number_heavy/1KB | 950 ns | 778 MiB/s |
| b1_split/parse_only/apollo_json/number_heavy/1MB | 1.24 ms | 807 MiB/s |
| b1_split/parse_only/apollo_json/string_escape_dense/100KB | 76.17 µs | 1289 MiB/s |
| b1_split/parse_only/apollo_json/string_escape_dense/10KB | 8.07 µs | 1241 MiB/s |
| b1_split/parse_only/apollo_json/string_escape_dense/10MB | 13.45 ms | 744 MiB/s |
| b1_split/parse_only/apollo_json/string_escape_dense/1KB | 884 ns | 1096 MiB/s |
| b1_split/parse_only/apollo_json/string_escape_dense/1MB | 1.06 ms | 940 MiB/s |
| b1_split/parse_only/apollo_json/string_escape_free/100KB | 13.00 µs | 7511 MiB/s |
| b1_split/parse_only/apollo_json/string_escape_free/10KB | 1.52 µs | 6460 MiB/s |
| b1_split/parse_only/apollo_json/string_escape_free/10MB | 1.97 ms | 5084 MiB/s |
| b1_split/parse_only/apollo_json/string_escape_free/1KB | 311 ns | 3356 MiB/s |
| b1_split/parse_only/apollo_json/string_escape_free/1MB | 173.91 µs | 5751 MiB/s |
| b1_split/parse_only/apollo_json/wide_object/100KB | 357.12 µs | 278 MiB/s |
| b1_split/parse_only/apollo_json/wide_object/10KB | 35.04 µs | 295 MiB/s |
| b1_split/parse_only/apollo_json/wide_object/10MB | 37.89 ms | 264 MiB/s |
| b1_split/parse_only/apollo_json/wide_object/1KB | 5.62 µs | 187 MiB/s |
| b1_split/parse_only/apollo_json/wide_object/1MB | 3.69 ms | 272 MiB/s |
| b1_split/parse_only/serde_json_bytes/deeply_nested/100KB | 1.36 ms | 72 MiB/s |
| b1_split/parse_only/serde_json_bytes/deeply_nested/10KB | 138.93 µs | 71 MiB/s |
| b1_split/parse_only/serde_json_bytes/deeply_nested/10MB | 156.46 ms | 64 MiB/s |
| b1_split/parse_only/serde_json_bytes/deeply_nested/1KB | 12.96 µs | 71 MiB/s |
| b1_split/parse_only/serde_json_bytes/deeply_nested/1MB | 15.21 ms | 66 MiB/s |
| b1_split/parse_only/serde_json_bytes/entity_heavy/100KB | 325.63 µs | 300 MiB/s |
| b1_split/parse_only/serde_json_bytes/entity_heavy/10KB | 32.40 µs | 314 MiB/s |
| b1_split/parse_only/serde_json_bytes/entity_heavy/10MB | 33.57 ms | 298 MiB/s |
| b1_split/parse_only/serde_json_bytes/entity_heavy/1KB | 3.35 µs | 319 MiB/s |
| b1_split/parse_only/serde_json_bytes/entity_heavy/1MB | 3.34 ms | 299 MiB/s |
| b1_split/parse_only/serde_json_bytes/list_heavy/100KB | 325.70 µs | 301 MiB/s |
| b1_split/parse_only/serde_json_bytes/list_heavy/10KB | 29.51 µs | 349 MiB/s |
| b1_split/parse_only/serde_json_bytes/list_heavy/10MB | 40.55 ms | 247 MiB/s |
| b1_split/parse_only/serde_json_bytes/list_heavy/1KB | 2.98 µs | 364 MiB/s |
| b1_split/parse_only/serde_json_bytes/list_heavy/1MB | 3.81 ms | 262 MiB/s |
| b1_split/parse_only/serde_json_bytes/number_heavy/100KB | 201.71 µs | 487 MiB/s |
| b1_split/parse_only/serde_json_bytes/number_heavy/10KB | 18.61 µs | 534 MiB/s |
| b1_split/parse_only/serde_json_bytes/number_heavy/10MB | 22.91 ms | 436 MiB/s |
| b1_split/parse_only/serde_json_bytes/number_heavy/1KB | 1.59 µs | 464 MiB/s |
| b1_split/parse_only/serde_json_bytes/number_heavy/1MB | 2.20 ms | 455 MiB/s |
| b1_split/parse_only/serde_json_bytes/string_escape_dense/100KB | 136.31 µs | 720 MiB/s |
| b1_split/parse_only/serde_json_bytes/string_escape_dense/10KB | 12.46 µs | 803 MiB/s |
| b1_split/parse_only/serde_json_bytes/string_escape_dense/10MB | 24.87 ms | 402 MiB/s |
| b1_split/parse_only/serde_json_bytes/string_escape_dense/1KB | 1.52 µs | 636 MiB/s |
| b1_split/parse_only/serde_json_bytes/string_escape_dense/1MB | 2.35 ms | 425 MiB/s |
| b1_split/parse_only/serde_json_bytes/string_escape_free/100KB | 24.10 µs | 4053 MiB/s |
| b1_split/parse_only/serde_json_bytes/string_escape_free/10KB | 2.79 µs | 3531 MiB/s |
| b1_split/parse_only/serde_json_bytes/string_escape_free/10MB | 3.85 ms | 2598 MiB/s |
| b1_split/parse_only/serde_json_bytes/string_escape_free/1KB | 475 ns | 2196 MiB/s |
| b1_split/parse_only/serde_json_bytes/string_escape_free/1MB | 316.26 µs | 3162 MiB/s |
| b1_split/parse_only/serde_json_bytes/wide_object/100KB | 440.04 µs | 226 MiB/s |
| b1_split/parse_only/serde_json_bytes/wide_object/10KB | 44.49 µs | 232 MiB/s |
| b1_split/parse_only/serde_json_bytes/wide_object/10MB | 46.11 ms | 217 MiB/s |
| b1_split/parse_only/serde_json_bytes/wide_object/1KB | 4.74 µs | 221 MiB/s |
| b1_split/parse_only/serde_json_bytes/wide_object/1MB | 4.54 ms | 221 MiB/s |
| b1_split/parse_only/simd_json/deeply_nested/100KB | 726.23 µs | 135 MiB/s |
| b1_split/parse_only/simd_json/deeply_nested/10KB | 76.53 µs | 129 MiB/s |
| b1_split/parse_only/simd_json/deeply_nested/10MB | 79.61 ms | 126 MiB/s |
| b1_split/parse_only/simd_json/deeply_nested/1KB | 7.09 µs | 129 MiB/s |
| b1_split/parse_only/simd_json/deeply_nested/1MB | 7.98 ms | 125 MiB/s |
| b1_split/parse_only/simd_json/entity_heavy/100KB | 170.04 µs | 575 MiB/s |
| b1_split/parse_only/simd_json/entity_heavy/10KB | 17.15 µs | 593 MiB/s |
| b1_split/parse_only/simd_json/entity_heavy/10MB | 19.53 ms | 512 MiB/s |
| b1_split/parse_only/simd_json/entity_heavy/1KB | 1.98 µs | 538 MiB/s |
| b1_split/parse_only/simd_json/entity_heavy/1MB | 1.74 ms | 574 MiB/s |
| b1_split/parse_only/simd_json/list_heavy/100KB | 169.46 µs | 578 MiB/s |
| b1_split/parse_only/simd_json/list_heavy/10KB | 16.90 µs | 610 MiB/s |
| b1_split/parse_only/simd_json/list_heavy/10MB | 27.42 ms | 365 MiB/s |
| b1_split/parse_only/simd_json/list_heavy/1KB | 1.98 µs | 548 MiB/s |
| b1_split/parse_only/simd_json/list_heavy/1MB | 2.51 ms | 398 MiB/s |
| b1_split/parse_only/simd_json/number_heavy/100KB | 163.37 µs | 601 MiB/s |
| b1_split/parse_only/simd_json/number_heavy/10KB | 15.88 µs | 625 MiB/s |
| b1_split/parse_only/simd_json/number_heavy/10MB | 21.40 ms | 467 MiB/s |
| b1_split/parse_only/simd_json/number_heavy/1KB | 1.49 µs | 496 MiB/s |
| b1_split/parse_only/simd_json/number_heavy/1MB | 1.94 ms | 516 MiB/s |
| b1_split/parse_only/simd_json/string_escape_dense/100KB | 78.93 µs | 1244 MiB/s |
| b1_split/parse_only/simd_json/string_escape_dense/10KB | 8.10 µs | 1236 MiB/s |
| b1_split/parse_only/simd_json/string_escape_dense/10MB | 12.53 ms | 798 MiB/s |
| b1_split/parse_only/simd_json/string_escape_dense/1KB | 1.08 µs | 895 MiB/s |
| b1_split/parse_only/simd_json/string_escape_dense/1MB | 971.22 µs | 1030 MiB/s |
| b1_split/parse_only/simd_json/string_escape_free/100KB | 33.91 µs | 2880 MiB/s |
| b1_split/parse_only/simd_json/string_escape_free/10KB | 3.33 µs | 2955 MiB/s |
| b1_split/parse_only/simd_json/string_escape_free/10MB | 4.61 ms | 2171 MiB/s |
| b1_split/parse_only/simd_json/string_escape_free/1KB | 599 ns | 1741 MiB/s |
| b1_split/parse_only/simd_json/string_escape_free/1MB | 421.16 µs | 2375 MiB/s |
| b1_split/parse_only/simd_json/wide_object/100KB | 222.13 µs | 447 MiB/s |
| b1_split/parse_only/simd_json/wide_object/10KB | 23.55 µs | 439 MiB/s |
| b1_split/parse_only/simd_json/wide_object/10MB | 28.60 ms | 350 MiB/s |
| b1_split/parse_only/simd_json/wide_object/1KB | 2.59 µs | 405 MiB/s |
| b1_split/parse_only/simd_json/wide_object/1MB | 2.61 ms | 385 MiB/s |
| b1_split/parse_only/sonic_rs/deeply_nested/100KB | 408.49 µs | 240 MiB/s |
| b1_split/parse_only/sonic_rs/deeply_nested/10KB | 39.70 µs | 249 MiB/s |
| b1_split/parse_only/sonic_rs/deeply_nested/10MB | 40.49 ms | 247 MiB/s |
| b1_split/parse_only/sonic_rs/deeply_nested/1KB | 3.69 µs | 249 MiB/s |
| b1_split/parse_only/sonic_rs/deeply_nested/1MB | 4.11 ms | 243 MiB/s |
| b1_split/parse_only/sonic_rs/entity_heavy/100KB | 74.89 µs | 1306 MiB/s |
| b1_split/parse_only/sonic_rs/entity_heavy/10KB | 7.28 µs | 1396 MiB/s |
| b1_split/parse_only/sonic_rs/entity_heavy/10MB | 7.66 ms | 1305 MiB/s |
| b1_split/parse_only/sonic_rs/entity_heavy/1KB | 796 ns | 1341 MiB/s |
| b1_split/parse_only/sonic_rs/entity_heavy/1MB | 764.13 µs | 1309 MiB/s |
| b1_split/parse_only/sonic_rs/list_heavy/100KB | 156.99 µs | 624 MiB/s |
| b1_split/parse_only/sonic_rs/list_heavy/10KB | 11.23 µs | 917 MiB/s |
| b1_split/parse_only/sonic_rs/list_heavy/10MB | 19.37 ms | 516 MiB/s |
| b1_split/parse_only/sonic_rs/list_heavy/1KB | 1.23 µs | 883 MiB/s |
| b1_split/parse_only/sonic_rs/list_heavy/1MB | 1.88 ms | 532 MiB/s |
| b1_split/parse_only/sonic_rs/number_heavy/100KB | 97.47 µs | 1008 MiB/s |
| b1_split/parse_only/sonic_rs/number_heavy/10KB | 8.97 µs | 1107 MiB/s |
| b1_split/parse_only/sonic_rs/number_heavy/10MB | 13.17 ms | 759 MiB/s |
| b1_split/parse_only/sonic_rs/number_heavy/1KB | 734 ns | 1008 MiB/s |
| b1_split/parse_only/sonic_rs/number_heavy/1MB | 1.25 ms | 801 MiB/s |
| b1_split/parse_only/sonic_rs/string_escape_dense/100KB | 119.64 µs | 820 MiB/s |
| b1_split/parse_only/sonic_rs/string_escape_dense/10KB | 12.03 µs | 832 MiB/s |
| b1_split/parse_only/sonic_rs/string_escape_dense/10MB | 19.60 ms | 510 MiB/s |
| b1_split/parse_only/sonic_rs/string_escape_dense/1KB | 1.20 µs | 810 MiB/s |
| b1_split/parse_only/sonic_rs/string_escape_dense/1MB | 1.73 ms | 577 MiB/s |
| b1_split/parse_only/sonic_rs/string_escape_free/100KB | 10.64 µs | 9182 MiB/s |
| b1_split/parse_only/sonic_rs/string_escape_free/10KB | 1.32 µs | 7441 MiB/s |
| b1_split/parse_only/sonic_rs/string_escape_free/10MB | 1.50 ms | 6679 MiB/s |
| b1_split/parse_only/sonic_rs/string_escape_free/1KB | 216 ns | 4818 MiB/s |
| b1_split/parse_only/sonic_rs/string_escape_free/1MB | 116.83 µs | 8560 MiB/s |
| b1_split/parse_only/sonic_rs/wide_object/100KB | 117.17 µs | 847 MiB/s |
| b1_split/parse_only/sonic_rs/wide_object/10KB | 9.99 µs | 1035 MiB/s |
| b1_split/parse_only/sonic_rs/wide_object/10MB | 15.47 ms | 646 MiB/s |
| b1_split/parse_only/sonic_rs/wide_object/1KB | 1.12 µs | 932 MiB/s |
| b1_split/parse_only/sonic_rs/wide_object/1MB | 1.47 ms | 684 MiB/s |
| b1_split/serialize_only/apollo_json/deeply_nested/100KB | 285.09 µs | 343 MiB/s |
| b1_split/serialize_only/apollo_json/deeply_nested/10KB | 24.74 µs | 400 MiB/s |
| b1_split/serialize_only/apollo_json/deeply_nested/10MB | 32.64 ms | 306 MiB/s |
| b1_split/serialize_only/apollo_json/deeply_nested/1KB | 2.52 µs | 364 MiB/s |
| b1_split/serialize_only/apollo_json/deeply_nested/1MB | 3.19 ms | 313 MiB/s |
| b1_split/serialize_only/apollo_json/entity_heavy/100KB | 76.82 µs | 1273 MiB/s |
| b1_split/serialize_only/apollo_json/entity_heavy/10KB | 7.02 µs | 1449 MiB/s |
| b1_split/serialize_only/apollo_json/entity_heavy/10MB | 8.58 ms | 1166 MiB/s |
| b1_split/serialize_only/apollo_json/entity_heavy/1KB | 758 ns | 1409 MiB/s |
| b1_split/serialize_only/apollo_json/entity_heavy/1MB | 827.38 µs | 1209 MiB/s |
| b1_split/serialize_only/apollo_json/list_heavy/100KB | 127.23 µs | 770 MiB/s |
| b1_split/serialize_only/apollo_json/list_heavy/10KB | 10.60 µs | 972 MiB/s |
| b1_split/serialize_only/apollo_json/list_heavy/10MB | 30.15 ms | 332 MiB/s |
| b1_split/serialize_only/apollo_json/list_heavy/1KB | 1.18 µs | 914 MiB/s |
| b1_split/serialize_only/apollo_json/list_heavy/1MB | 2.90 ms | 344 MiB/s |
| b1_split/serialize_only/apollo_json/number_heavy/100KB | 84.97 µs | 1156 MiB/s |
| b1_split/serialize_only/apollo_json/number_heavy/10KB | 5.90 µs | 1683 MiB/s |
| b1_split/serialize_only/apollo_json/number_heavy/10MB | 15.12 ms | 661 MiB/s |
| b1_split/serialize_only/apollo_json/number_heavy/1KB | 539 ns | 1372 MiB/s |
| b1_split/serialize_only/apollo_json/number_heavy/1MB | 1.45 ms | 689 MiB/s |
| b1_split/serialize_only/apollo_json/string_escape_dense/100KB | 3.86 µs | 25430 MiB/s |
| b1_split/serialize_only/apollo_json/string_escape_dense/10KB | 425 ns | 23562 MiB/s |
| b1_split/serialize_only/apollo_json/string_escape_dense/10MB | 434.99 µs | 22990 MiB/s |
| b1_split/serialize_only/apollo_json/string_escape_dense/1KB | 104 ns | 9331 MiB/s |
| b1_split/serialize_only/apollo_json/string_escape_dense/1MB | 38.92 µs | 25692 MiB/s |
| b1_split/serialize_only/apollo_json/string_escape_free/100KB | 5.76 µs | 16960 MiB/s |
| b1_split/serialize_only/apollo_json/string_escape_free/10KB | 715 ns | 13749 MiB/s |
| b1_split/serialize_only/apollo_json/string_escape_free/10MB | 962.61 µs | 10388 MiB/s |
| b1_split/serialize_only/apollo_json/string_escape_free/1KB | 138 ns | 7569 MiB/s |
| b1_split/serialize_only/apollo_json/string_escape_free/1MB | 63.96 µs | 15637 MiB/s |
| b1_split/serialize_only/apollo_json/wide_object/100KB | 101.74 µs | 976 MiB/s |
| b1_split/serialize_only/apollo_json/wide_object/10KB | 9.02 µs | 1147 MiB/s |
| b1_split/serialize_only/apollo_json/wide_object/10MB | 12.89 ms | 776 MiB/s |
| b1_split/serialize_only/apollo_json/wide_object/1KB | 920 ns | 1139 MiB/s |
| b1_split/serialize_only/apollo_json/wide_object/1MB | 1.23 ms | 818 MiB/s |
| b1_split/serialize_only/serde_json_bytes/deeply_nested/100KB | 325.32 µs | 301 MiB/s |
| b1_split/serialize_only/serde_json_bytes/deeply_nested/10KB | 33.08 µs | 299 MiB/s |
| b1_split/serialize_only/serde_json_bytes/deeply_nested/10MB | 301.21 ms | 33 MiB/s |
| b1_split/serialize_only/serde_json_bytes/deeply_nested/1KB | 2.17 µs | 424 MiB/s |
| b1_split/serialize_only/serde_json_bytes/deeply_nested/1MB | 29.33 ms | 34 MiB/s |
| b1_split/serialize_only/serde_json_bytes/entity_heavy/100KB | 94.17 µs | 1038 MiB/s |
| b1_split/serialize_only/serde_json_bytes/entity_heavy/10KB | 9.67 µs | 1051 MiB/s |
| b1_split/serialize_only/serde_json_bytes/entity_heavy/10MB | 10.41 ms | 961 MiB/s |
| b1_split/serialize_only/serde_json_bytes/entity_heavy/1KB | 1.10 µs | 975 MiB/s |
| b1_split/serialize_only/serde_json_bytes/entity_heavy/1MB | 958.74 µs | 1043 MiB/s |
| b1_split/serialize_only/serde_json_bytes/list_heavy/100KB | 122.86 µs | 798 MiB/s |
| b1_split/serialize_only/serde_json_bytes/list_heavy/10KB | 11.49 µs | 896 MiB/s |
| b1_split/serialize_only/serde_json_bytes/list_heavy/10MB | 20.47 ms | 489 MiB/s |
| b1_split/serialize_only/serde_json_bytes/list_heavy/1KB | 1.36 µs | 794 MiB/s |
| b1_split/serialize_only/serde_json_bytes/list_heavy/1MB | 1.81 ms | 551 MiB/s |
| b1_split/serialize_only/serde_json_bytes/number_heavy/100KB | 117.76 µs | 834 MiB/s |
| b1_split/serialize_only/serde_json_bytes/number_heavy/10KB | 11.52 µs | 862 MiB/s |
| b1_split/serialize_only/serde_json_bytes/number_heavy/10MB | 16.51 ms | 606 MiB/s |
| b1_split/serialize_only/serde_json_bytes/number_heavy/1KB | 1.06 µs | 696 MiB/s |
| b1_split/serialize_only/serde_json_bytes/number_heavy/1MB | 1.48 ms | 675 MiB/s |
| b1_split/serialize_only/serde_json_bytes/string_escape_dense/100KB | 64.14 µs | 1530 MiB/s |
| b1_split/serialize_only/serde_json_bytes/string_escape_dense/10KB | 6.33 µs | 1580 MiB/s |
| b1_split/serialize_only/serde_json_bytes/string_escape_dense/10MB | 10.89 ms | 919 MiB/s |
| b1_split/serialize_only/serde_json_bytes/string_escape_dense/1KB | 691 ns | 1402 MiB/s |
| b1_split/serialize_only/serde_json_bytes/string_escape_dense/1MB | 952.21 µs | 1050 MiB/s |
| b1_split/serialize_only/serde_json_bytes/string_escape_free/100KB | 41.96 µs | 2328 MiB/s |
| b1_split/serialize_only/serde_json_bytes/string_escape_free/10KB | 4.45 µs | 2210 MiB/s |
| b1_split/serialize_only/serde_json_bytes/string_escape_free/10MB | 5.56 ms | 1797 MiB/s |
| b1_split/serialize_only/serde_json_bytes/string_escape_free/1KB | 636 ns | 1640 MiB/s |
| b1_split/serialize_only/serde_json_bytes/string_escape_free/1MB | 420.43 µs | 2379 MiB/s |
| b1_split/serialize_only/serde_json_bytes/wide_object/100KB | 125.47 µs | 791 MiB/s |
| b1_split/serialize_only/serde_json_bytes/wide_object/10KB | 12.14 µs | 852 MiB/s |
| b1_split/serialize_only/serde_json_bytes/wide_object/10MB | 16.15 ms | 619 MiB/s |
| b1_split/serialize_only/serde_json_bytes/wide_object/1KB | 1.28 µs | 818 MiB/s |
| b1_split/serialize_only/serde_json_bytes/wide_object/1MB | 1.44 ms | 697 MiB/s |
| b1_split/serialize_only/simd_json/deeply_nested/100KB | 239.49 µs | 409 MiB/s |
| b1_split/serialize_only/simd_json/deeply_nested/10KB | 25.29 µs | 392 MiB/s |
| b1_split/serialize_only/simd_json/deeply_nested/10MB | 29.49 ms | 339 MiB/s |
| b1_split/serialize_only/simd_json/deeply_nested/1KB | 2.17 µs | 424 MiB/s |
| b1_split/serialize_only/simd_json/deeply_nested/1MB | 2.58 ms | 387 MiB/s |
| b1_split/serialize_only/simd_json/entity_heavy/100KB | 103.29 µs | 947 MiB/s |
| b1_split/serialize_only/simd_json/entity_heavy/10KB | 10.08 µs | 1008 MiB/s |
| b1_split/serialize_only/simd_json/entity_heavy/10MB | 12.26 ms | 815 MiB/s |
| b1_split/serialize_only/simd_json/entity_heavy/1KB | 1.02 µs | 1048 MiB/s |
| b1_split/serialize_only/simd_json/entity_heavy/1MB | 1.08 ms | 929 MiB/s |
| b1_split/serialize_only/simd_json/list_heavy/100KB | 160.78 µs | 610 MiB/s |
| b1_split/serialize_only/simd_json/list_heavy/10KB | 14.46 µs | 712 MiB/s |
| b1_split/serialize_only/simd_json/list_heavy/10MB | 25.30 ms | 395 MiB/s |
| b1_split/serialize_only/simd_json/list_heavy/1KB | 1.56 µs | 695 MiB/s |
| b1_split/serialize_only/simd_json/list_heavy/1MB | 2.25 ms | 445 MiB/s |
| b1_split/serialize_only/simd_json/number_heavy/100KB | 116.51 µs | 843 MiB/s |
| b1_split/serialize_only/simd_json/number_heavy/10KB | 10.44 µs | 951 MiB/s |
| b1_split/serialize_only/simd_json/number_heavy/10MB | 18.36 ms | 545 MiB/s |
| b1_split/serialize_only/simd_json/number_heavy/1KB | 872 ns | 848 MiB/s |
| b1_split/serialize_only/simd_json/number_heavy/1MB | 1.62 ms | 619 MiB/s |
| b1_split/serialize_only/simd_json/string_escape_dense/100KB | 53.27 µs | 1843 MiB/s |
| b1_split/serialize_only/simd_json/string_escape_dense/10KB | 5.45 µs | 1837 MiB/s |
| b1_split/serialize_only/simd_json/string_escape_dense/10MB | 12.89 ms | 776 MiB/s |
| b1_split/serialize_only/simd_json/string_escape_dense/1KB | 532 ns | 1819 MiB/s |
| b1_split/serialize_only/simd_json/string_escape_dense/1MB | 985.19 µs | 1015 MiB/s |
| b1_split/serialize_only/simd_json/string_escape_free/100KB | 15.85 µs | 6163 MiB/s |
| b1_split/serialize_only/simd_json/string_escape_free/10KB | 1.82 µs | 5410 MiB/s |
| b1_split/serialize_only/simd_json/string_escape_free/10MB | 3.72 ms | 2686 MiB/s |
| b1_split/serialize_only/simd_json/string_escape_free/1KB | 211 ns | 4949 MiB/s |
| b1_split/serialize_only/simd_json/string_escape_free/1MB | 177.32 µs | 5640 MiB/s |
| b1_split/serialize_only/simd_json/wide_object/100KB | 162.86 µs | 610 MiB/s |
| b1_split/serialize_only/simd_json/wide_object/10KB | 15.23 µs | 679 MiB/s |
| b1_split/serialize_only/simd_json/wide_object/10MB | 22.76 ms | 439 MiB/s |
| b1_split/serialize_only/simd_json/wide_object/1KB | 1.45 µs | 723 MiB/s |
| b1_split/serialize_only/simd_json/wide_object/1MB | 1.88 ms | 533 MiB/s |
| b1_split/serialize_only/sonic_rs/deeply_nested/100KB | 342.12 µs | 286 MiB/s |
| b1_split/serialize_only/sonic_rs/deeply_nested/10KB | 35.01 µs | 283 MiB/s |
| b1_split/serialize_only/sonic_rs/deeply_nested/10MB | 39.09 ms | 256 MiB/s |
| b1_split/serialize_only/sonic_rs/deeply_nested/1KB | 3.52 µs | 261 MiB/s |
| b1_split/serialize_only/sonic_rs/deeply_nested/1MB | 3.57 ms | 280 MiB/s |
| b1_split/serialize_only/sonic_rs/entity_heavy/100KB | 88.71 µs | 1102 MiB/s |
| b1_split/serialize_only/sonic_rs/entity_heavy/10KB | 9.46 µs | 1075 MiB/s |
| b1_split/serialize_only/sonic_rs/entity_heavy/10MB | 10.24 ms | 976 MiB/s |
| b1_split/serialize_only/sonic_rs/entity_heavy/1KB | 1.12 µs | 951 MiB/s |
| b1_split/serialize_only/sonic_rs/entity_heavy/1MB | 886.04 µs | 1129 MiB/s |
| b1_split/serialize_only/sonic_rs/list_heavy/100KB | 173.68 µs | 564 MiB/s |
| b1_split/serialize_only/sonic_rs/list_heavy/10KB | 15.30 µs | 673 MiB/s |
| b1_split/serialize_only/sonic_rs/list_heavy/10MB | 20.28 ms | 493 MiB/s |
| b1_split/serialize_only/sonic_rs/list_heavy/1KB | 1.51 µs | 715 MiB/s |
| b1_split/serialize_only/sonic_rs/list_heavy/1MB | 1.88 ms | 533 MiB/s |
| b1_split/serialize_only/sonic_rs/number_heavy/100KB | 136.30 µs | 721 MiB/s |
| b1_split/serialize_only/sonic_rs/number_heavy/10KB | 12.66 µs | 784 MiB/s |
| b1_split/serialize_only/sonic_rs/number_heavy/10MB | 17.61 ms | 568 MiB/s |
| b1_split/serialize_only/sonic_rs/number_heavy/1KB | 1.02 µs | 727 MiB/s |
| b1_split/serialize_only/sonic_rs/number_heavy/1MB | 1.59 ms | 630 MiB/s |
| b1_split/serialize_only/sonic_rs/string_escape_dense/100KB | 42.34 µs | 2318 MiB/s |
| b1_split/serialize_only/sonic_rs/string_escape_dense/10KB | 4.27 µs | 2343 MiB/s |
| b1_split/serialize_only/sonic_rs/string_escape_dense/10MB | 7.66 ms | 1305 MiB/s |
| b1_split/serialize_only/sonic_rs/string_escape_dense/1KB | 446 ns | 2172 MiB/s |
| b1_split/serialize_only/sonic_rs/string_escape_dense/1MB | 415.11 µs | 2409 MiB/s |
| b1_split/serialize_only/sonic_rs/string_escape_free/100KB | 9.88 µs | 9890 MiB/s |
| b1_split/serialize_only/sonic_rs/string_escape_free/10KB | 1.35 µs | 7312 MiB/s |
| b1_split/serialize_only/sonic_rs/string_escape_free/10MB | 1.60 ms | 6243 MiB/s |
| b1_split/serialize_only/sonic_rs/string_escape_free/1KB | 278 ns | 3752 MiB/s |
| b1_split/serialize_only/sonic_rs/string_escape_free/1MB | 105.20 µs | 9507 MiB/s |
| b1_split/serialize_only/sonic_rs/wide_object/100KB | 150.03 µs | 662 MiB/s |
| b1_split/serialize_only/sonic_rs/wide_object/10KB | 15.67 µs | 660 MiB/s |
| b1_split/serialize_only/sonic_rs/wide_object/10MB | 16.32 ms | 613 MiB/s |
| b1_split/serialize_only/sonic_rs/wide_object/1KB | 1.62 µs | 646 MiB/s |
| b1_split/serialize_only/sonic_rs/wide_object/1MB | 1.51 ms | 663 MiB/s |
| b2_merge/disjoint_siblings/apollo_json/100KB | 937 ns | 104388 MiB/s |
| b2_merge/disjoint_siblings/apollo_json/10KB | 884 ns | 11299 MiB/s |
| b2_merge/disjoint_siblings/apollo_json/10MB | 901 ns | 11097776 MiB/s |
| b2_merge/disjoint_siblings/apollo_json/1KB | 872 ns | 1349 MiB/s |
| b2_merge/disjoint_siblings/apollo_json/1MB | 882 ns | 1134443 MiB/s |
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
| b2_merge/overlapping_entities/apollo_json/100KB | 202.90 µs | 435 MiB/s |
| b2_merge/overlapping_entities/apollo_json/10KB | 22.87 µs | 393 MiB/s |
| b2_merge/overlapping_entities/apollo_json/10MB | 20.47 ms | 440 MiB/s |
| b2_merge/overlapping_entities/apollo_json/1KB | 3.90 µs | 329 MiB/s |
| b2_merge/overlapping_entities/apollo_json/1MB | 1.98 ms | 456 MiB/s |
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
| b2_merge/repeated_subtree/apollo_json/100KB | 121.60 µs | 840 MiB/s |
| b2_merge/repeated_subtree/apollo_json/10KB | 16.24 µs | 699 MiB/s |
| b2_merge/repeated_subtree/apollo_json/10MB | 12.96 ms | 772 MiB/s |
| b2_merge/repeated_subtree/apollo_json/1KB | 2.46 µs | 508 MiB/s |
| b2_merge/repeated_subtree/apollo_json/1MB | 1.14 ms | 884 MiB/s |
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
| b3_sparse_access/read_modify/apollo_json/deeply_nested/100KB | 36.33 µs | - |
| b3_sparse_access/read_modify/apollo_json/deeply_nested/10KB | 34.65 µs | - |
| b3_sparse_access/read_modify/apollo_json/deeply_nested/10MB | 94.94 µs | - |
| b3_sparse_access/read_modify/apollo_json/deeply_nested/1KB | 14.39 µs | - |
| b3_sparse_access/read_modify/apollo_json/deeply_nested/1MB | 44.38 µs | - |
| b3_sparse_access/read_modify/apollo_json/entity_heavy/100KB | 3.47 µs | - |
| b3_sparse_access/read_modify/apollo_json/entity_heavy/10KB | 2.52 µs | - |
| b3_sparse_access/read_modify/apollo_json/entity_heavy/10MB | 74.20 µs | - |
| b3_sparse_access/read_modify/apollo_json/entity_heavy/1KB | 2.41 µs | - |
| b3_sparse_access/read_modify/apollo_json/entity_heavy/1MB | 10.96 µs | - |
| b3_sparse_access/read_modify/apollo_json/list_heavy/100KB | 2.77 µs | - |
| b3_sparse_access/read_modify/apollo_json/list_heavy/10KB | 2.06 µs | - |
| b3_sparse_access/read_modify/apollo_json/list_heavy/10MB | 51.17 µs | - |
| b3_sparse_access/read_modify/apollo_json/list_heavy/1KB | 1.84 µs | - |
| b3_sparse_access/read_modify/apollo_json/list_heavy/1MB | 7.56 µs | - |
| b3_sparse_access/read_modify/apollo_json/number_heavy/100KB | 2.48 µs | - |
| b3_sparse_access/read_modify/apollo_json/number_heavy/10KB | 1.82 µs | - |
| b3_sparse_access/read_modify/apollo_json/number_heavy/10MB | 51.37 µs | - |
| b3_sparse_access/read_modify/apollo_json/number_heavy/1KB | 1.74 µs | - |
| b3_sparse_access/read_modify/apollo_json/number_heavy/1MB | 7.49 µs | - |
| b3_sparse_access/read_modify/apollo_json/string_escape_dense/100KB | 5.84 µs | - |
| b3_sparse_access/read_modify/apollo_json/string_escape_dense/10KB | 4.65 µs | - |
| b3_sparse_access/read_modify/apollo_json/string_escape_dense/10MB | 65.00 µs | - |
| b3_sparse_access/read_modify/apollo_json/string_escape_dense/1KB | 2.09 µs | - |
| b3_sparse_access/read_modify/apollo_json/string_escape_dense/1MB | 12.38 µs | - |
| b3_sparse_access/read_modify/apollo_json/string_escape_free/100KB | 3.94 µs | - |
| b3_sparse_access/read_modify/apollo_json/string_escape_free/10KB | 1.96 µs | - |
| b3_sparse_access/read_modify/apollo_json/string_escape_free/10MB | 201.65 µs | - |
| b3_sparse_access/read_modify/apollo_json/string_escape_free/1KB | 1.57 µs | - |
| b3_sparse_access/read_modify/apollo_json/string_escape_free/1MB | 22.50 µs | - |
| b3_sparse_access/read_modify/apollo_json/wide_object/100KB | 8.24 µs | - |
| b3_sparse_access/read_modify/apollo_json/wide_object/10KB | 7.94 µs | - |
| b3_sparse_access/read_modify/apollo_json/wide_object/10MB | 14.39 µs | - |
| b3_sparse_access/read_modify/apollo_json/wide_object/1KB | 2.40 µs | - |
| b3_sparse_access/read_modify/apollo_json/wide_object/1MB | 9.03 µs | - |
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
| b6_cache_compose/entity_fragments/apollo_json/entity_cache/10MB | 8.94 µs | 256 MiB/s |
| b6_cache_compose/entity_fragments/apollo_json/entity_cache/1MB | 9.16 µs | 250 MiB/s |
| b6_cache_compose/entity_fragments/serde_json_bytes/entity_cache/10MB | 7.17 µs | 319 MiB/s |
| b6_cache_compose/entity_fragments/serde_json_bytes/entity_cache/1MB | 7.02 µs | 326 MiB/s |
| b6_cache_compose/entity_fragments/simd_json/entity_cache/10MB | 9.04 µs | 253 MiB/s |
| b6_cache_compose/entity_fragments/simd_json/entity_cache/1MB | 8.89 µs | 257 MiB/s |
| b6_cache_compose/entity_fragments/sonic_rs/entity_cache/10MB | 6.47 µs | 353 MiB/s |
| b6_cache_compose/entity_fragments/sonic_rs/entity_cache/1MB | 6.37 µs | 359 MiB/s |
| b6_cache_compose/list_fragments/apollo_json/entity_cache/10MB | 5.13 ms | 878 MiB/s |
| b6_cache_compose/list_fragments/apollo_json/entity_cache/1MB | 444.51 µs | 1013 MiB/s |
| b6_cache_compose/list_fragments/serde_json_bytes/entity_cache/10MB | 12.84 ms | 351 MiB/s |
| b6_cache_compose/list_fragments/serde_json_bytes/entity_cache/1MB | 1.04 ms | 434 MiB/s |
| b6_cache_compose/list_fragments/simd_json/entity_cache/10MB | 17.37 ms | 259 MiB/s |
| b6_cache_compose/list_fragments/simd_json/entity_cache/1MB | 1.62 ms | 278 MiB/s |
| b6_cache_compose/list_fragments/sonic_rs/entity_cache/10MB | 5.94 ms | 758 MiB/s |
| b6_cache_compose/list_fragments/sonic_rs/entity_cache/1MB | 524.20 µs | 859 MiB/s |
| b7_serialize_forms/chunks_16k/apollo_json/entity_heavy/10MB | 10.56 ms | 947 MiB/s |
| b7_serialize_forms/chunks_16k/apollo_json/entity_heavy/1MB | 1.03 ms | 973 MiB/s |
| b7_serialize_forms/chunks_16k/apollo_json/string_escape_free/10MB | 1.76 ms | 5684 MiB/s |
| b7_serialize_forms/chunks_16k/apollo_json/string_escape_free/1MB | 160.97 µs | 6213 MiB/s |
| b7_serialize_forms/to_bytes/apollo_json/entity_heavy/10MB | 8.42 ms | 1188 MiB/s |
| b7_serialize_forms/to_bytes/apollo_json/entity_heavy/1MB | 816.85 µs | 1225 MiB/s |
| b7_serialize_forms/to_bytes/apollo_json/string_escape_free/10MB | 948.35 µs | 10545 MiB/s |
| b7_serialize_forms/to_bytes/apollo_json/string_escape_free/1MB | 63.99 µs | 15629 MiB/s |
| b7_serialize_forms/to_vec/apollo_json/entity_heavy/10MB | 8.46 ms | 1182 MiB/s |
| b7_serialize_forms/to_vec/apollo_json/entity_heavy/1MB | 813.61 µs | 1229 MiB/s |
| b7_serialize_forms/to_vec/apollo_json/string_escape_free/10MB | 947.60 µs | 10553 MiB/s |
| b7_serialize_forms/to_vec/apollo_json/string_escape_free/1MB | 65.64 µs | 15236 MiB/s |
| b7_serialize_forms/write_to_sink/apollo_json/entity_heavy/10MB | 10.53 ms | 950 MiB/s |
| b7_serialize_forms/write_to_sink/apollo_json/entity_heavy/1MB | 1.04 ms | 966 MiB/s |
| b7_serialize_forms/write_to_sink/apollo_json/string_escape_free/10MB | 1.75 ms | 5709 MiB/s |
| b7_serialize_forms/write_to_sink/apollo_json/string_escape_free/1MB | 158.19 µs | 6322 MiB/s |
| b8_cursor_writes/cursor/apollo_json/entity_heavy/10MB | 76.33 µs | - |
| b8_cursor_writes/cursor/apollo_json/entity_heavy/1MB | 9.50 µs | - |
| b8_cursor_writes/set_path/apollo_json/entity_heavy/10MB | 73.71 µs | - |
| b8_cursor_writes/set_path/apollo_json/entity_heavy/1MB | 9.45 µs | - |
