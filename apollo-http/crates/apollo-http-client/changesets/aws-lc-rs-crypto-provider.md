---
type: feat
description: switch TLS crypto provider from ring to aws-lc-rs
---

`apollo-http-client` now links `aws-lc-rs` as its rustls crypto provider.
`ring` is no longer in the dependency tree.
