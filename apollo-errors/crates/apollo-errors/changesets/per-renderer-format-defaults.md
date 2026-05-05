---
type: feat!
description: per-renderer format defaults and NegotiationConfig::with_format_config API
---

`Renderer::GraphQL` now automatically applies `CamelCase` fields and
`ScreamingSnakeCase` codes — no configuration required. All other renderers
continue to use `SnakeCase` fields and `Default` codes.

**Breaking:** `NegotiationConfig::with_format_config_config(FormatConfig)` is replaced by `with_format_config(Renderer, FormatConfig)`, which overrides the built-in default
for a specific renderer.

```rust
// Before
NegotiationConfig::new()
    .with_format_config_config(FormatConfig {
        field_case: FieldCase::CamelCase,
        code_case: CodeCase::ScreamingSnakeCase,
    });

// After — applies only to the JSON renderer
NegotiationConfig::new()
    .with_format_config(Renderer::Json, FormatConfig {
        field_case: FieldCase::CamelCase,
        code_case: CodeCase::ScreamingSnakeCase,
    });
```

**Breaking:** Services using `Renderer::GraphQL` without an explicit format override will now produce `camelCase` extension field names and `SCREAMING_SNAKE_CASE` error codes.
