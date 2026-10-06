---
type: feat
description: measure each batch of global checks sent to Redis
---

`RedisGlobalCheck` records every batch it forwards on the `apollo.qos.rate_limit.store.duration`
histogram, in seconds, and on an `apollo.qos.rate_limit.store` span. One batch holds all global
checks of a request, so each request records at most one sample, however many limits and Redis
Cluster slot groups it has. The measurement covers connection waits, every slot group and
`NOSCRIPT` recovery. A batch the circuit breaker refuses records nothing; the breaker's own
telemetry covers it.

A batch in which every check gets a decision, including a quota rejection, has no `error.type`.
Otherwise `error.type` classifies the batch's error, or its first check in request order without a
decision, as `unavailable`, `unauthorized`, `timeout`, `protocol`, `cancelled` for a batch dropped
before it completed, or `_OTHER`, and the span has status Error. A failed slot group still fails
only its own checks. These signals carry no limit names or classes.
