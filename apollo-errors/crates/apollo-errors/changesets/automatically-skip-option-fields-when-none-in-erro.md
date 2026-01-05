---
type: fix
description: fix compilation error when using Option fields in error extensions
---

Extension fields with `Option<T>` types now compile correctly. Previously, using
`Option<T>` would fail because `Option` doesn't implement `Display`.

This applies to all output formats (JSON, GraphQL, JSON-RPC, HTML) and works
for both struct and enum error types.