---
type: feat!
description: add transparent variant support for error enums
---

Transparent variants delegate all error trait implementations to an inner error
type, enabling seamless error wrapping without duplicating error metadata.

Use `#[error(transparent)]` on a single-field tuple variant:
```rust
#[derive(Error)]
enum MyError {
    #[error("specific error")]
    #[diagnostic(code(my::error))]
    Specific,
    
    #[error(transparent)]
    Inner(OtherError),
}
```

The transparent variant forwards Display, Debug, Error::source, and all
miette::Diagnostic methods to the inner type.