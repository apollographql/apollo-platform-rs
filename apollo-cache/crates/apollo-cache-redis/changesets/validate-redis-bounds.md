---
type: fix!
description: reject zero Redis timeouts and inconsistent pool bounds in cache configuration
---

The `redis` section of a cache configuration now rejects a zero
`connection_timeout`, a zero `response_timeout`, and a `pool.min_idle` greater
than `pool.max_size`. Parsing points at the offending setting. For a
configuration built in code, `RedisCacheConfig::build` returns
`BuildError::Client`.

A zero `connection_timeout` or a `pool.min_idle` above `pool.max_size` used to
panic in `build`. A zero `response_timeout` was accepted. Cache operations then
timed out unless Redis replied almost at once.

**Migration:** set each timeout above zero, or remove it to use the default.
Keep `pool.min_idle` at or below `pool.max_size`.

Before:

```yaml
redis:
  response_timeout: 0s
```

After:

```yaml
redis:
  response_timeout: 500ms
```
