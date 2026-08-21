---
type: feat
description: read individual validation failures with `ValidationErrors::messages`
---

`ValidationErrors::messages` reports each failure on its own — the pointer to the value that
broke a rule, the rule, and its help text — so a host that deserializes configuration through
its own system can read which value broke what without a YAML document to render a diagnostic
against.

`ValidationErrors::reported` hands back each failure as the diagnostic the rule reported, so a
caller can downcast one it raised itself and act on it rather than only render it.
