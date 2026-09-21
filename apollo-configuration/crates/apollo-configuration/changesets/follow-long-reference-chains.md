---
type: fix
description: follow reference chains of any length, stopping only at a cycle
---

In expansion and redaction, long `$ref` chains were cut off before reaching their terminal schema.
Expansion could not learn the declared type, leaving a `${...}` value at an integer field as a
string that then failed validation. Redaction conservatively treated public values reached through
such chains as secret in diagnostics.

Chains are now followed to their end whatever their length. A chain that revisits a node cycles, and
is refused as before.
