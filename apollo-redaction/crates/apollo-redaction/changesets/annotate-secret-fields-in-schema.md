---
type: fix
description: annotate Redacted fields in the generated JSON Schema, so consumers can identify secret paths before a typed value exists
---

`Redacted<T, R>`'s generated JSON Schema now carries an `x-apollo-secret: true` annotation, and gets its own `Redacted<...>` schema definition rather than reusing `T`'s. Previously a `Redacted<T>` field was indistinguishable from a plain `T` field in the schema, which meant nothing running before deserialization — schema validation, diagnostic rendering — could tell a value was meant to be secret.

`serde_json` is now a dependency of the `schemars` feature, needed to build the annotation.
