---
type: feat
description: auto-set span status from Result in block forms
---

The `span!` macro block forms now automatically set span status based on the return value:

- `Result::Ok(_)` → span status set to `Ok`
- `Result::Err(e)` → span status set to `Error` with error message
- Non-`Result` types → span status unchanged

```rust
use apollo_opentelemetry::span;

fn process() -> Result<(), String> {
    span!("process", {
        do_work()?;
        Ok(())
    }) // Status automatically set based on Ok/Err
}
```

Use `span_result!` directly when you need explicit control over when status is set:

```rust
use apollo_opentelemetry::{span, span_result};

fn process() -> Result<(), String> {
    span!("process", {
        let result = do_step_one();
        span_result!(result)
        // Do some other processing
        result
    })
}
```
