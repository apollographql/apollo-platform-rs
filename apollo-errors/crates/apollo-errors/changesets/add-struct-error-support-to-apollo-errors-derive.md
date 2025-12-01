---
type: feat!
description: add struct error support to apollo-errors-derive
---

The derive macro now supports defining errors as structs in addition to enums.
Struct errors behave like single-variant enums, supporting all the same attributes
(`#[diagnostic]`, `#[http_status]`, `#[extension]`, `#[redact]`).

Transparent enum variants can now also wrap struct errors, delegating all error
trait implementations to the inner struct.