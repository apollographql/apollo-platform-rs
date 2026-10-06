---
type: feat
description: free rate-limit state that no limit uses once its spend has refilled
---

Each distinct limit and rate in a `RateLimitState` is a generation that counts towards
`max_generations`, now including global limits. When a request needs a new generation and the
state is full, generations that no request is using and whose spent allowance has refilled
completely are forgotten to make room. A limit that stops being used therefore frees its capacity
one `per` after its last admission, while a limit that comes back before then continues its spent
budget.
