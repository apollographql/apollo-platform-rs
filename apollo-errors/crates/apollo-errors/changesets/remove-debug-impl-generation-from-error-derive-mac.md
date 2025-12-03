---
type: refactor!
description: remove Debug impl generation from Error derive macro

---

The `Error` derive macro no longer generates a `Debug` implementation.
You must now explicitly derive `Debug` alongside `Error`:

```rust
// Before
#[derive(Error)]
pub enum MyError { ... }

// After
#[derive(Debug, Error)]
pub enum MyError { ... }
```

This change gives users control over their `Debug` implementation,
allowing custom formatting or use of other debug derive macros.