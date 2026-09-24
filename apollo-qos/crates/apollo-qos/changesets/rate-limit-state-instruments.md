---
type: feat
description: report configured rate-limit budgets and local state occupancy
---

A `RateLimitState` reports the budgets of every active configuration on the
`apollo.qos.rate_limit.max` and `apollo.qos.rate_limit.period` gauges, including idle budgets and
local fallbacks, so dashboards can compare a class's accepted request rate with its configured
allowance. Each value carries `apollo.qos.rate_limit.mode`, the limit's policy and rate classes,
`apollo.qos.rate_limit.scope`, and `apollo.qos.rate_limit.decided_by` for the budget's source:
`local`, `global` or `fallback`. When budgets that share those attributes have different rates,
for example while an old and a new configuration overlap during a reload, neither is reported.
A configuration's budgets stop being reported when its `ConfigurationLease` is dropped.

`RateLimitState::reserve` therefore takes the `AllowedClasses` of the configuration's layers and
the `MetricClasses` of each configured limit:

```rust
let reservation = state.reserve(limits, &classes, [(&name, &entry, &MetricClasses::new("account", "default"))])?;
```

The `apollo.qos.rate_limit.key.count` up-down counter reports the client budgets held by local
limits and fallbacks, and `apollo.qos.rate_limit.evictions` counts budgets forgotten to stay within
`max_keys` before their spend refilled, for example after a reload lowers `max_keys`. Both carry the
mode and the policy class the local limit was created with.
