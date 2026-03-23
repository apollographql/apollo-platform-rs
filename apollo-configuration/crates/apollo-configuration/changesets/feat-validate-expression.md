---
type: feat
description: "`#[config(validate = ...)]` now accepts arbitrary expressions, not just function paths"
---

The `validate` argument in `#[config(validate = ...)]` and `#[configuration(validate = ...)]`
previously only accepted a plain function path (bare identifier or module path). It now accepts
any expression, enabling factory calls and inline closures:

```rust
// Factory returning a configured validator:
#[config(required, validate = min_length(3))]
name: String,

// Inline closure:
#[config(required, validate = |v: &String, mut e: ErrorCollector<'_>| {
    if v.contains(' ') { e.report_simple("must not contain spaces"); }
})]
slug: String,
```

The new `all!` macro combines multiple validators on a single field:

```rust
#[config(required, validate = all!(is_file, has_extension("pem")))]
certificate: std::path::PathBuf,
```
