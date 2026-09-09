---
type: feat!
description: name environment variables and CLI flags in diagnostics for injected configuration values
---

Use `ParseYamlOptions::inject` to override configuration values with values read from environment
variables or CLI flags. Errors name the variable or flag that supplied an invalid value.
With a variable provider configured, `${env.X}` references in overrides expand too.
Empty paths, non-object ancestors, populated objects at the target path, and duplicate or
overlapping injections are rejected.

Schema errors mask injected values, including values inside a YAML section that failed
validation. Deserialization and simple validation errors also replace messages containing a
literal, nonempty string from an injected value. Numbers and booleans are checked when the
error location is marked secret. Keep secrets out of custom diagnostic messages passed to
`ErrorCollector::report` or `report_at`; these messages are printed as supplied.

For errors involving several fields, use `errors.report_at(["left", "right"], diagnostic)`
or `errors.report_simple_at(["left", "right"], message)` to name their injection sources.
Pass child property names or array indices relative to the current collector.

**Migration:** change `#[label]` fields supplied by `ErrorCollector::span()` from
`SourceSpan` to `Option<SourceSpan>` so injected values omit the YAML label. For multiple
labels, collect `[a.label("…"), b.label("…")].into_iter().flatten()`.
