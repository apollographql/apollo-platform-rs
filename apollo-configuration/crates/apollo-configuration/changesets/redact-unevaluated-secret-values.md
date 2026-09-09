---
type: fix
description: redact secrets in unevaluated schema values and invalid expansion references
---

Diagnostics now honor secret annotations under `unevaluatedProperties` and
`unevaluatedItems`, including errors that quote an array's rejected items.
Because evaluation can depend on sibling schemas, these annotations conservatively
redact matching container values even if another schema evaluates them.

Unprefixed `${...}` values at secret fields are redacted in diagnostic snippets.

Standalone `validate()` preserves custom messages. Its documentation now explains
that validators must keep secrets out of those messages; this path has no document
or schema to identify sensitive values.
