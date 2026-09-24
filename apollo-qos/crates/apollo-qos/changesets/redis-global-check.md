---
type: feat
description: add a Redis check service for shared rate-limit budgets
---

`rate_limit::store::redis::RedisGlobalCheck` answers a batch of global checks atomically in Redis
with the crate's Lua script, using the Redis clock so every instance shares one timeline. It
stores every budget under a deployment namespace and accepts any Redis client through the small
`RedisScriptRunner` trait, which sends the script and returns its reply.

On Redis Cluster, checks are grouped by hash slot and the groups run concurrently. A failed group
fails only its own checks, and results always come back in request order. Malformed replies and
malformed or non-string stored state are reported as protocol errors for the affected checks,
never as admissions, and such state is left untouched. The script needs Redis 6.2 or later.
