---
type: feat
description: auto-set span status from Result in #[traced] functions
---

The `#[traced]` attribute macro now automatically sets span status based on the function's return value:

- `Result::Ok(_)` → span status set to `Ok`
- `Result::Err(e)` → span status set to `Error` with error message
- Non-`Result` types → span status unchanged

This works correctly with the `?` operator - early returns via `?` will set the error status:

```rust
use apollo_opentelemetry::traced;

#[traced("process")]
fn process() -> Result<(), String> {
    do_work()?;  // If this fails, span status is set to Error
    Ok(())       // If this returns, span status is set to Ok
}
```

For manual control within `span!` blocks, use `span_result!` explicitly:

```rust
use apollo_opentelemetry::{span, span_result};

fn process() -> Result<(), String> {
    span!("process", {
        let result = do_step_one();
        span_result!(result);  // Explicitly set span status
        result
    })
}
```
