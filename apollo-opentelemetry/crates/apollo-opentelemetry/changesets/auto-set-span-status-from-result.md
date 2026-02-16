---
type: feat!
description: auto-set span status from Result in span! and #[traced]
---

**Breaking change:** The `span!` macro sync block form now requires explicit closure syntax.

Before:
```rust
span!("process", { do_work() })
```

After:
```rust
span!("process", || { do_work() })
span!("process", move || { do_work() })  // move closure also supported
```

This change makes the closure explicit, so users naturally expect `?` to return from the closure rather than the parent function.

Both `span!` closure/async forms and `#[traced]` functions now automatically set span status based on the return value:

- `Result::Ok(_)` → span status set to `Ok`
- `Result::Err(e)` → span status set to `Error` with error message
- Non-`Result` types → span status unchanged

```rust
use apollo_opentelemetry::span;

fn process() -> Result<(), String> {
    span!("process", || {
        do_work()?;  // ? returns from closure, status set to Error
        Ok(())       // status set to Ok
    })
}
```

Use `span_result!` directly when you need explicit control over when status is set:

```rust
use apollo_opentelemetry::{span, span_result};

fn process() -> Result<(), String> {
    span!("process", || {
        let result = do_step_one();
        span_result!(result);
        // Do some other processing
        result
    })
}
```
