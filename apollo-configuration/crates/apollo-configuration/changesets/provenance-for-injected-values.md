---
type: feat!
description: name environment variables and CLI flags in diagnostics for injected configuration values
---

Use `ParseYamlOptions::inject` to supply values at configuration paths from environment
variables or command-line flags. Validation errors for injected values name their source.
Injections are applied before expansion, so `${env.X}` references inside them still expand.
Empty paths, non-object ancestors, populated objects at the target path, and duplicate or
overlapping injections are rejected.

Schema errors for injected values use `jsonschema`'s masked messages. The crate also checks
schema, deserialization, and `ErrorCollector::report_simple` messages for literal occurrences
of nonempty string leaves in the injected value. Number and boolean leaves are checked only
when the schema marks the error location secret. A match replaces the entire message with a
generic error. Custom diagnostics passed to `ErrorCollector::report` retain their messages;
callers must keep sensitive values out of them.

**Migration:** `ErrorCollector::span` now returns `Option<miette::SourceSpan>`. Change the
`#[label]` fields it supplies to `Option<SourceSpan>` to omit labels for injected values.
For multiple labels, collect the values returned by `ErrorCollector::label`:
`[a.label("…"), b.label("…")].into_iter().flatten().collect()`.
