---
type: feat
description: add span_attr, span_ok and span_err macros
---

Adds three new public macros for manipulating the current span from within
instrumented code:

- `span_attr!("key" = value, ...)` - sets one or more attributes on the current span
- `span_err!("message", args...)` - marks the span status as error with a formatted message
- `span_ok!()` - marks the span status as ok