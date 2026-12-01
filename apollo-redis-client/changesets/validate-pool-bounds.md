---
type: fix!
description: reject zero Redis timeouts and inconsistent pool bounds
---

A zero `connection_timeout` or a `pool.min_idle` greater than `pool.max_size`
used to panic at client creation. A zero `response_timeout` was accepted.
Commands then timed out unless Redis replied almost at once. Configuration
parsing now rejects these values and points at the offending setting. A client
built in code returns an `InvalidClientConfig` error that names each failed
check. `min_idle` may equal `max_size`.

**Migration:** set each timeout above zero, or remove it to use the default
(`1s` to connect, `500ms` for a response). Keep `pool.min_idle` at or below
`pool.max_size`.

Before:

```yaml
response_timeout: 0s
pool: { max_size: 5, min_idle: 10 }
```

After:

```yaml
response_timeout: 500ms
pool: { max_size: 5, min_idle: 5 }
```
