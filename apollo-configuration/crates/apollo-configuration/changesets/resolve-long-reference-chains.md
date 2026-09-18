---
type: fix
description: follow long acyclic schema reference chains consistently
---

Whole-value expansions now use the terminal type of `$ref` chains with 32 or more
references. Secret discovery follows the same chains without treating their length
as a reason to redact public fields. Cyclic or unresolved chains remain conservatively
redacted, and expansions whose type cannot be resolved remain strings.
