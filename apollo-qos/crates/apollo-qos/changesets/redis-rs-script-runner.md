---
type: feat
description: add a redis-rs script runner and runner conformance checks
---

With the new `redis` feature, `RedisRsScriptRunner` runs the Redis check service's script over
an `apollo-redis-client` connection pool, writing every key under a deployment namespace. It
recovers from a missing script with redis-rs's script helper and never resends a script after a
timeout, a dropped connection or cancellation, because the script may already have spent quota.
It refuses Redis Cluster clients that could resend commands: create them with
`RedisClient::new_at_most_once`.

The `redis-conformance` feature exposes checks that any Redis script runner can run against a
real Redis or Redis Cluster: exact burst decisions with the Redis clock, namespaced keys,
missing-script recovery, preserved script errors, request order, no over-admission under
contention from several instances, and state expiry.
