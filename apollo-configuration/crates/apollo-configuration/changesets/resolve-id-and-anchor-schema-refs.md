---
type: fix
description: resolve $id- and $anchor-based schema references
---

Redaction and `${...}` expansion now resolve a `$ref` naming a subschema's `$id` or a named
`$anchor`, not only a `#/...` JSON Pointer. Previously, a secret field reached only through such
a reference could reach a diagnostic in clear text, and its declared type went undetected during
expansion.
