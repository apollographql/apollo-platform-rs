---
type: feat
description: mark concurrency-limit rejection spans with apollo.qos.concurrency_limit.exceeded = true
---

The `apollo.qos.concurrency_limit` span now carries
`apollo.qos.concurrency_limit.exceeded = true` on rejection, matching
the existing `apollo.qos.body_size_limit.exceeded` pattern. Operators
can filter rejection traces in tools that don't surface metric-side
labels.
