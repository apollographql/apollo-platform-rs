---
type: fix
description: redact secrets in unevaluated schema values and invalid expansion references
---

Diagnostics now honor secret annotations under `unevaluatedProperties` and
`unevaluatedItems`, including errors that quote an array's rejected items.
Because evaluation can depend on sibling schemas, these annotations conservatively
redact matching container values even if another schema evaluates them.

Unprefixed `${...}` values at secret fields are redacted in diagnostic snippets.

Standalone `validate()` now replaces simple custom-validation messages with
`value failed custom validation`, because it has no source values or schema to
identify secrets. Callers supplying structured diagnostics must still keep
sensitive values out of those messages.
