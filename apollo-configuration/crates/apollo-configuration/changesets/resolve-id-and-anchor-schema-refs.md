---
type: fix
description: resolve $id- and $anchor-based schema references
---

Secret redaction and `${...}` expansion now follow references to `$id` resources and named
anchors within a custom schema, including relative references beneath a nested `$id`.
This prevents referenced secrets from appearing in diagnostics and lets expanded values use
the referenced field's declared type. Reference resolution uses the selected or declared draft.

A schema whose reference cannot be resolved now reports the reference itself rather than the
underlying registry failure.
