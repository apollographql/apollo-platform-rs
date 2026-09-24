---
type: feat!
description: label rate-limit checks with bounded policy and rate classes, and count failed limit lists
---

Rate-limit metrics never carry limit names, which can come from an external policy service and
be unbounded. Each `ResolvedLimit` now names a `MetricClasses` pair instead, and
`RateLimitLayer::new` takes the `AllowedClasses` its metrics may carry: at most 16 policy classes
and 8 rate classes. A class outside those lists records as `other`, which cannot be listed.

```rust
let classes = AllowedClasses::new(["edge", "account"], ["default", "priority"])?;
let layer = RateLimitLayer::new(state.clone(), store, classes, limits);

// In the limits callback:
ResolvedLimit::new(name, key, limit, MetricClasses::new("account", tier), kind)
```

`apollo.qos.rate_limit.requests` records `apollo.qos.rate_limit.policy_class` and
`apollo.qos.rate_limit.rate_class` on every check. Checks by `rate_limit::RateLimitLayer` record
`other` for both.

When the enforced limits of a request cannot be resolved or checked, the counter is incremented
once for that request, with status `rejected`, reason and `error.type` `callback_error`, and
`apollo.qos.rate_limit.error.code` set to the error's Apollo diagnostic code, such as
`rate_limit::invalid_policy`, or `_OTHER` for an error without one. These records have no class or
scope attributes.
