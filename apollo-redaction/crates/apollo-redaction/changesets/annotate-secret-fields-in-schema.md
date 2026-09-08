---
type: fix
description: annotate Redacted fields in the generated JSON Schema, so consumers can identify secret paths before a typed value exists
---

A `Redacted<T>` field used to generate exactly the schema `T` does, which made it indistinguishable from a plain `T`. For:

```rust
#[configuration]
struct ApiConfig {
    api_key: Redacted<String>,
}
```

the generated schema was:

```json
{ "properties": { "api_key": { "type": "string" } } }
```

and is now:

```json
{ "properties": { "api_key": { "type": "string", "x-apollo-secret": true } } }
```

`Redacted<T, R>` also gets its own schema definition rather than reusing `T`'s, so a type used both redacted and plain in the same configuration produces two distinct schemas instead of one shared one that would carry the annotation to both.

The annotation is what lets anything running *before* deserialization tell that a value is meant to be secret — schema validation and diagnostic rendering both work on the untyped document, where no `Redacted<T>` exists yet to ask. `apollo-configuration` uses it to keep secrets out of parse errors.

`serde_json` becomes a dependency of the `schemars` feature, needed to build the annotation.
