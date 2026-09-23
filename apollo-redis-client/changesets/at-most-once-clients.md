---
type: feat
description: add clients that send each command at most once
---

`RedisClient::new_at_most_once` creates a client whose Redis Cluster connections never resend a
command after a dropped connection or a timeout, so a command that is not idempotent, such as a
script that spends rate-limit quota, cannot run twice. Commands that hit a moved slot fail
instead of following the redirection, and later commands route correctly once the slot map is
refreshed. Single-server clients already send each command at most once.

`RedisClient::is_cluster` and `RedisClient::sends_at_most_once` report how a client was built.
