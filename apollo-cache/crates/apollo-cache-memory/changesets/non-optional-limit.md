---
type: feat!
description: make `InMemoryConfig::limit` non-optional
---

`InMemoryConfig::limit` is now a required property. When `limit` is omitted from configuration it
takes the `DEFAULT_LIMIT` type parameter, and the generated JSON schema no longer accepts `null`.

Use `InMemoryConfig::default()` to get the default limit programmatically.

Before:

```rust
let config = InMemoryConfig::<256> { limit: None };
```

After:

```rust
let config = InMemoryConfig::<256>::default();
```
