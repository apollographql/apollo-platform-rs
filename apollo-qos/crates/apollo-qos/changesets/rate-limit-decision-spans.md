---
type: feat
description: trace each rate-limit decision on an apollo.qos.rate_limit span
---

`rate_limit::layer::RateLimitLayer` records an `apollo.qos.rate_limit` span for every limit it
checks and for every list of limits that could not be resolved, so a single request's decisions
can be diagnosed without putting limit names on metrics.

Each span has the attributes of the matching `apollo.qos.rate_limit.requests` or
`apollo.qos.rate_limit.observations` count, plus `apollo.qos.rate_limit.mode`. The span of a
checked limit also records its `apollo.qos.rate_limit.name` and
`apollo.qos.rate_limit.rejection_kind` and, when a budget decided, that budget's
`apollo.qos.rate_limit.limit`, `apollo.qos.rate_limit.period`, `apollo.qos.rate_limit.remaining`
and `apollo.qos.rate_limit.reset_after`. A span with an `error.type`, such as an enforced rejection
or an observed check the store could not answer, has status Error. Client keys are never recorded.

The spans of one request start before the limits callback runs and end once every decision and
fallback is known, before the inner service is called.
