---
type: feat!
description: error catalog exposes all code case variants as CodeMetadata
---

`ErrorVariantMetadata.code` is now a `CodeMetadata` struct instead of `&'static str`, exposing all five pre-computed case variants alongside the original form.

**Breaking:** The `code` field on `ErrorVariantMetadata` (returned by `error_catalog()`) changed type. Update any code that reads it directly:

```rust
// Before
let code: &str = variant.code;

// After
let code: &str = variant.code.default;  // original form, e.g. "config::invalid_port"
// or use a specific variant:
let screaming: &str = variant.code.screaming_snake; // "CONFIG_INVALID_PORT"
let camel: &str = variant.code.camel;               // "configInvalidPort"
let pascal: &str = variant.code.pascal;             // "ConfigInvalidPort"
let kebab: &str = variant.code.kebab;               // "config-invalid-port"
```

The JSON representation of the catalog also changes: `"code"` is now an object with `default`, `screamingSnake`, `camel`, `pascal`, and `kebab` keys.
