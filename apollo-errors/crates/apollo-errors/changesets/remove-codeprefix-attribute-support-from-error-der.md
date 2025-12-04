---
type: refactor!
description: remove code_prefix attribute support from error derive macro
---

The `#[error_props(code_prefix = "...")]` attribute has been removed. Error codes must now be specified in full directly in the `#[diagnostic(code(...))]` attribute.

Migration: Replace prefixed codes with full codes:
```rust
// Before
#[error_props(code_prefix = "MY_APP")]
pub enum MyError {
    #[diagnostic(code(auth::invalid))]
    InvalidAuth,
}

// After
pub enum MyError {
    #[diagnostic(code(MY_APP_AUTH_INVALID))]
    InvalidAuth,
}
```