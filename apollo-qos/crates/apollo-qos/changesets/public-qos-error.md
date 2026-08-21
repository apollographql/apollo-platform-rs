---
type: feat
description: expose `QosError` so a caller can identify which layer rejected a request
---

`QosError` is public, so every rejection — the rate limiter turning a caller away, the
concurrency limiter shedding load, a body over the size limit — is identifiable by type rather
than by a status the wrapped service also returns. Find it on the failure you were handed with
`apollo_errors::find_in` and render your own response for it, leaving every other error alone.

The enum is `#[non_exhaustive]`: match with a `_` arm.
