---
type: fix
description: redact secret fields reached through local JSON Pointer references
---

Diagnostics now redact secret fields reached through local JSON Pointer references, including
draft-07 `#/definitions/Name` references and paths outside `$defs`. Previously, error snippets
could expose these fields in clear text.
