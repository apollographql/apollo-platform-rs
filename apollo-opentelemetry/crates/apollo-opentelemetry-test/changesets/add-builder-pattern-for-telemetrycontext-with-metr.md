---
type: feat!
description: add builder pattern for TelemetryContext with metric view support
---

Introduces `TelemetryContext::builder()` for configuring test telemetry with
custom metric views. Views allow renaming metrics, changing aggregations,
filtering attributes, or dropping metrics entirely during tests.

**Breaking change:** `TelemetryContext::with_stdout()` and `TelemetryContext::with_buffer()`
have been removed. Use the builder pattern instead:

```rust
// Before
let ctx = TelemetryContext::with_stdout();

// After
let ctx = TelemetryContext::builder().with_stdout().build();
```

Builder with views:

```rust
let ctx = TelemetryContext::builder()
    .with_view(|instrument: &Instrument| {
        if instrument.name() == "internal.counter" {
            Some(StreamBuilder::default().with_name("public.counter").build().unwrap())
        } else {
            None
        }
    })
    .with_stdout()
    .build();
```