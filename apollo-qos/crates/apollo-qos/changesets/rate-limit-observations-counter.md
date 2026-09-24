---
type: feat
description: count observed rate-limit checks on their own counter
---

`rate_limit::layer::RateLimitLayer` counts each check of an observed limit on
`apollo.qos.rate_limit.observations`, so operators can see what a candidate policy would do before
enforcing it. Observed checks are no longer silent, and never appear on
`apollo.qos.rate_limit.requests`.

Each check records the limit's classes and scope, and
`apollo.qos.rate_limit.observation.outcome`:

- `would_allow` (reason `admitted`) or `would_reject` (reason `quota_exhausted`) when its budget
  was checked.
- `cannot_evaluate` (reason, `error.type` `store_unavailable`, code `rate_limit::unavailable`) when
  the store could not answer. `apollo.qos.rate_limit.observation.fallback_outcome` records whether
  the limit's `on_unavailable` policy would allow or reject. A check the store could not answer is
  never counted as `would_allow`, even when its fallback admits.

An observed list that cannot be resolved or checked is counted once, with `cannot_evaluate`, reason
and `error.type` `callback_error`, and the error's diagnostic code or `_OTHER`.
