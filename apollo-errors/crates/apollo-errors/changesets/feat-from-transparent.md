---
type: feat!
description: support `#[from]` attribute on transparent variants
---

Apply `#[from]` to transparent variants in an error enum to generate a `From<T>` implementation:

```rust
use apollo_errors::Error;
use apollo_errors::miette;

#[derive(Debug, Error, miette::Diagnostic)]
enum AppError {
    #[error(transparent)]
    #[diagnostic(transparent)]
    Request(#[from] RequestError),
}
```

**Breaking**: using `#[source]` on a transparent variant is now an error. Previously, the attribute
would be silently ignored. A `source()` implementation is always generated for transparent variants.
