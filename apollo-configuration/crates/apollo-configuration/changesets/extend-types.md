---
type: feat
description: support more `std` and ecosystem types in configuration
---

These types can now be used in configuration:
- `std::path::PathBuf`
- `std::collections::BTreeMap`
- `std::collections::VecDeque`
- Unsized types in `Arc` and `Box`, such as `Arc<str>` and `Box<[i32]>`
- Fixed-size `[T; N]` arrays
- [`indexmap::IndexSet`](https://docs.rs/indexmap/2/indexmap/set/struct.IndexSet.html) behind the `indexmap` feature

Additionally, new wrapper types are introduced:
- `apollo_configuration::types::HeaderMap` wraps [`http::HeaderMap`](https://docs.rs/http/1/http/header/struct.HeaderMap.html) behind the `http` feature
- `apollo_configuration::types::ByteSize` wraps [`bytesize::ByteSize`](https://docs.rs/bytesize/2/bytesize/struct.ByteSize.html) behind the `bytesize` feature
