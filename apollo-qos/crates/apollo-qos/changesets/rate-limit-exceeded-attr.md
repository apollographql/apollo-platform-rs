---
type: feat
description: mark rate-limit rejection spans with apollo.qos.rate_limit.exceeded = true
---

The `apollo.qos.rate_limit` span now carries
`apollo.qos.rate_limit.exceeded = true` on rejection, matching the
existing `apollo.qos.body_size_limit.exceeded` and
`apollo.qos.concurrency_limit.exceeded` patterns. Operators can filter
rejection traces in tools that don't surface metric-side labels.
