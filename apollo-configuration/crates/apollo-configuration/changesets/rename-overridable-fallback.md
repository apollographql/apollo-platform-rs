---
type: feat!
description: rename the Overridable fallback to default
---

Rename `Overridable::global` to `default` in Rust and configuration documents.
`resolve(key)` uses `default` when the key has no override. Overrides still replace
the whole value.

Replace `global:` with `default:`. The old spelling and other unknown fields are rejected.
