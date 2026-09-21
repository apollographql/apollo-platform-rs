---
type: fix
description: resolve bundled custom meta-schemas before selecting the validation draft
---

Caller-supplied schemas can declare a custom `$schema` whose meta-schema is bundled
in the same document. Parsing now resolves that meta-schema's underlying draft
before preparing reference resolution, coercion, and redaction, instead of panicking.
An explicit `.draft(...)` still takes precedence. Unavailable or invalid schemas
return an `invalid_schema` error.
