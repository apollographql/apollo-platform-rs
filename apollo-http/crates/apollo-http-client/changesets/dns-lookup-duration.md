---
type: feat
description: emit dns.lookup.duration metric on every DNS resolution
---

`apollo-http-client` now records a `dns.lookup.duration` histogram on every DNS
resolution attempt. Successful lookups carry `dns.question.name`; failed lookups
also set `error.type` (`host_not_found`, `timed_out`, or `_OTHER`).

Bucket boundaries follow the OTel DNS semantic conventions advisory boundaries.
