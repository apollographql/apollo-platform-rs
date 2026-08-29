---
type: fix
description: stop secrets leaking into parse diagnostics through the source snippet and schema-validation messages
---

`Redacted<T>` withheld a value from the deserialization error message, but the diagnostic's document snippet still showed the surrounding config — including the secret a few lines below the label. Two further cases leaked independently of `Redacted`, because they were detected before deserialization, against the raw config: a schema-validation error on a secret field embedded the value in its message, and an error on a neighboring field rendered a snippet that happened to include the secret line.

All three are now redacted: the document shown alongside a diagnostic has every secret value replaced with `[REDACTED]`, and a schema-validation message about a secret field is scrubbed the same way `Redacted` already scrubs deserialization messages.
