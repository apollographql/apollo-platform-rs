---
type: feat
description: add clients that send each command at most once
---

`RedisClient::new_at_most_once` creates a client whose Redis Cluster connections never resend a
command after a dropped connection or a timeout, so a command that is not idempotent, such as a
script that spends rate-limit quota, cannot run twice. Single-server clients already send each
command at most once.

Because the Cluster client has a single retry budget, these clients also stop following
redirections. While a slot migrates, commands for keys that have already moved fail with `ASK`
(or `TRYAGAIN`) until the migration finishes. The first command after a slot moves fails with
`MOVED`, after which the refreshed slot map routes commands correctly. During a failover, commands
fail with `CLUSTERDOWN` until a new primary takes over.

`RedisClient::is_cluster` and `RedisClient::sends_at_most_once` report how a client was built.
