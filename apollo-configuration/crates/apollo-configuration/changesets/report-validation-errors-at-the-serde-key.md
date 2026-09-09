---
type: fix
description: report custom validation errors at the key serde reads, not the Rust field name
---

A custom `Validate` error was reported under the Rust identifier, snake_cased. When a
`#[serde(rename)]` or `#[serde(rename_all)]` made the deserialized key something else, that path
matched nothing in the document, and the diagnostic pointed at the first character of the file
instead of at the offending value:

```
  × you're cooked
   ╭────
 1 │ not_nested: { timeout_secs: 1 }
   · ▲
   · ╰── you're cooked
   ╰────
```

The key now follows serde: a field's or variant's own `rename` wins, then the container's
`rename_all` (`rename_all_fields` for the fields of an enum's struct variants), then the
identifier as written. Only the deserialization side of a split
`rename(deserialize = ..., serialize = ...)` is read.

Struct fields previously had their identifiers snake_cased on the way into a diagnostic, though a
struct gets no `rename_all` from `#[configuration]` and serde reads those keys verbatim; the same
was true of the fields of an enum's struct variants. Both now report the identifier unchanged.

Relatedly, `#[serde(...)]` on a `#[configuration]` struct no longer fails to compile with "derive
helper attribute is used before it is introduced". Container attributes are emitted after the
generated derive, as they already were for enums.
