---
type: fix
description: render a validation failure without YAML behind it as the message alone
---

A failure reported against a value with no YAML behind it — a configuration built in code, or one
a host deserialized through its own system, checked with `validate` — no longer renders an empty
snippet frame. It renders as the message alone. This covers both the failures a
validation rule reports and a failure to deserialize the value.
