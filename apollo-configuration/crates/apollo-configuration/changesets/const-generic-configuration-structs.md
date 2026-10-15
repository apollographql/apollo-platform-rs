---
type: feat
description: support const generic parameters on `#[configuration]` structs
---

The `#[configuration]` attribute now supports const generic parameters.

Const generic parameters can be used in custom defaults and validation functions:

```rust
#[configuration]
struct CacheConfig<const DEFAULT_LIMIT: u64> {
    #[config(default = DEFAULT_LIMIT)]
    limit: u64,
}
```

Type parameters and lifetime parameters are not yet supported.
