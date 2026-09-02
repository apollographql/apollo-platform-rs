---
type: fix
description: an error about a configuration value set outside the document no longer points at the first line of the file
---

A configuration value written by an environment variable or a command-line flag never appeared in
the document, so there is no line to label. That previously produced an empty span at byte 0, and
an error about such a value pointed at the first character of a file that says nothing about it.

`CorsConfigError`'s label fields are now `Option<miette::SourceSpan>`, filled from
`ErrorCollector::span`, which changed shape for the same reason. `#[label]` on an
`Option<SourceSpan>` renders no label, so a diagnostic built from a missing span omits it and
names the environment variable or flag that supplied the value instead.
