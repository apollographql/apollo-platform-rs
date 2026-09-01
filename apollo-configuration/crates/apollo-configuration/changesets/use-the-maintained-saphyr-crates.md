---
type: fix
description: parse YAML through the maintained saphyr crates instead of a pinned fork
---

`apollo-configuration` now depends directly on the upstream `saphyr` and `saphyr-parser` crates instead of an internal fork pinned to their 0.0.7 release. That release could enter an infinite loop on certain malformed or short YAML input. Parsing untrusted or malformed configuration now returns a parse error instead of hanging.
