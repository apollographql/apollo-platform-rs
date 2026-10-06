---
type: feat!
description: count each limiter's requests on its own counter with namespaced attributes
---

The shared `apollo.platform.qos.limits.requests` counter is replaced by one counter per limiter.
Its attributes move under each limiter's namespace, matching the keys on the limiter's span.

| Limiter | Counter | Attributes |
| --- | --- | --- |
| Concurrency | `apollo.qos.concurrency_limit.requests` | `apollo.qos.concurrency_limit.name`, `apollo.qos.concurrency_limit.status` |
| Body size | `apollo.qos.body_size_limit.requests` | `apollo.qos.body_size_limit.name`, `apollo.qos.body_size_limit.status` |
| Rate | `apollo.qos.rate_limit.requests` | see below |

`apollo.qos.rate_limit.requests` counts each enforced rate-limit check, from both
`rate_limit::RateLimitLayer` and `rate_limit::layer::RateLimitLayer`. Every check records
`apollo.qos.rate_limit.scope` (`local` or `global`), `apollo.qos.rate_limit.decided_by`
(`local`, `global` or `fallback`), `apollo.qos.rate_limit.status` (`accepted` or `rejected`) and
`apollo.qos.rate_limit.reason` (`admitted`, `quota_exhausted` or `store_unavailable`). A rejection
also records `error.type` (`quota_exhausted`, `capacity_exhausted` or `store_unavailable`) and
`apollo.qos.rate_limit.error.code`, the diagnostic code of the rejection. Limit names are no longer
counter attributes; they remain on the `apollo.qos.rate_limit` span of
`rate_limit::RateLimitLayer`.

**Migration:** update dashboards and alerts that query `apollo.platform.qos.limits.requests`:

- `limit.kind = "concurrency"` becomes `apollo.qos.concurrency_limit.requests`, and
  `limit.kind = "body_size"` becomes `apollo.qos.body_size_limit.requests`. Replace `limit.name`
  and `limit.status` with that counter's `name` and `status` attributes.
- `limit.kind = "rate"` becomes `apollo.qos.rate_limit.requests`. Replace `limit.status` with
  `apollo.qos.rate_limit.status`. A query grouped by `limit.name` can no longer be split by layer
  name.
