---
type: feat
description: add OTel span and counter metric for SigV4 signing attempts
---

`apollo-http-sigv4` now emits a span and a counter metric for every signing
attempt.

**Span** `apollo.sigv4.signing` — present on every attempt, carries
`apollo.sigv4.signing.service` and `cloud.region`. Failed attempts additionally
set `error.type` (`credential_error` for credential resolution failures,
`signing_error` for all other failures).

**Counter** `apollo.sigv4.signing.requests` (unit: `{request}`) — incremented on
every attempt, carries `apollo.sigv4.signing.service`. Failed attempts
additionally set `error.type` with the same values as the span.
