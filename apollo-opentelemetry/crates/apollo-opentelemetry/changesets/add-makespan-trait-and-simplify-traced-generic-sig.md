---
type: feat!
description: add `MakeSpan` trait and simplify `traced` generic signature
---

`ServiceBuilderExt::traced` now accepts any `MakeSpan<Req>` implementation, not
just closures. Use a named struct when you need to carry configuration into span
creation or compose layers in a context where closures can't be named as types.

Closures continue to work unchanged — the blanket impl covers all
`Fn(&Req) -> SpanBuilder`.

**Breaking change:** code that explicitly turbofish `::traced::<F, Req>(...)` must
be updated to `::traced::<F>(...)`. Code that passes a closure without turbofishing
is unaffected.
