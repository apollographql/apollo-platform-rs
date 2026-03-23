---
type: feat
description: add RAII metric recording helpers in `metrics` module
---

Adds `apollo_opentelemetry::metrics` with helpers that ensure metrics are always recorded when a scope exits — including on future cancellation. Attributes that are only known after the operation (e.g. status codes, error types) can be added at any point before drop via `set`.

- Track concurrent operations: increment on entry, decrement automatically on exit
- Record a counter value on exit, with the ability to update or cancel it beforehand
- Record elapsed duration on exit, with optional cancellation and late attribute setting
- Record a histogram value on exit, with the ability to update or cancel it beforehand

```rust
async fn handle_request(
    active_requests: UpDownCounter<i64>,
    duration: Histogram<f64>,
    response_body_size: Histogram<f64>,
) {
    let _active = active_requests.add_active([]);
    let mut timer = duration.record_duration_on_drop([KeyValue::new("http.method", "GET")]);
    let mut size = response_body_size.record_on_drop(0.0, []);

    // ... handle request ...

    // Outcome attributes set after the fact — recorded correctly even if cancelled
    timer.set(KeyValue::new("http.status", 200_i64));
    size.value(1024.0);
}
```

