---
type: feat!
description: add struct error support to apollo-errors-derive
---

Extends the derive macro to support struct-based errors in addition to enums.
Struct errors provide a simpler alternative when only a single error variant
is needed, avoiding unnecessary enum wrapping.

Struct errors support the same attributes as enum variants:
- `#[error("message")]` for the error message
- `#[diagnostic(code(...))]` for diagnostic codes
- `#[diagnostic(help(...))]`, `#[diagnostic(url(...))]`, `#[diagnostic(severity(...))]`
- `#[http_status(...)]` for HTTP status codes
- Field attributes: `#[extension]`, `#[source]`, `#[related]`, `#[label]`, `#[source_code]`
- Redaction strategies on fields