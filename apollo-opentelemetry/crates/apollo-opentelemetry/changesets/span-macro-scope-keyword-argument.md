---
type: feat!
description: scope in span! is now a named keyword argument

---

The `scope:` parameter in the `span!` macro is now a named keyword argument
instead of a positional first argument, consistent with `parent:` and `kind:`.

**Before:**

```rust
span!(my_scope, "name", kind: SpanKind::Server, || { ... })
```

**After:**

```rust
span!("name", scope: my_scope, kind: SpanKind::Server, || { ... })
```
