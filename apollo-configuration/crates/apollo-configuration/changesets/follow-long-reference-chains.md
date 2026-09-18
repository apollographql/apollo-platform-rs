---
type: fix
description: follow reference chains of any length, stopping only at a cycle
---

A long `$ref` chain was abandoned partway, so the schema it terminates in was never read. Expansion
could not learn the declared type, leaving a `${...}` value at an integer field as a string that
then failed validation, and redaction treated a plain value reached through such a chain as secret.

Chains are now followed to their end whatever their length. A chain that revisits a node cycles, and
is refused as before.
