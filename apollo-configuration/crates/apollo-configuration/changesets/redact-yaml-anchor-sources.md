---
type: fix
description: redact YAML anchor sources used by secret fields
---

Diagnostics now redact the original anchor when a secret field uses a YAML alias.
Aliases to objects and arrays preserve redaction of their secret children while
keeping public siblings readable.
