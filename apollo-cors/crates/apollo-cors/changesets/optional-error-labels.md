---
type: fix!
description: error labels are optional, because a configuration value set outside the document has no line to point at
---

`CorsConfigError`'s label fields are now `Option<miette::SourceSpan>` rather than `SourceSpan`.

They are filled from `ErrorCollector::span`, which changed shape for the same reason: a
configuration value written by an environment variable or a command-line flag never appeared in
the document, so there is no line to label. Previously that produced an empty span at byte 0, and
an error about such a value pointed at the first character of a file that says nothing about it.

`#[label]` on an `Option<SourceSpan>` renders no label at all, so a diagnostic built from a
missing span now simply omits it — and the error names the environment variable or flag that
supplied the value instead.

**Migration:** if you construct these variants yourself, wrap the span in `Some`.
