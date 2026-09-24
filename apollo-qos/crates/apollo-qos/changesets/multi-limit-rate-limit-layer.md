---
type: feat
description: add a rate-limit layer that checks every local and global limit of a request
---

`rate_limit::layer::RateLimitLayer` asks an application callback which limits apply to each
request, first the enforced limits and then the observed ones, and calls the inner service only if
every enforced limit admits. Every limit is checked even after one rejects, and each admitting
limit spends one unit of its budget. The enforced list is validated before anything is spent: more
than 64 limits, a repeated name or an out-of-range limit fails the request with
`RateLimitError::InvalidPolicy`.

Observed limits (`mode: observe`) run the same checks against their own budgets, spend only when
they would admit, and never reject a request. An invalid observed list is dropped without
affecting enforced limits.

Local budgets live in a `RateLimitState` bounded by the new `rate_limit::config::StateLimits`
configuration type: per mode, at most `max_generations` distinct limit and rate combinations and
`max_total_keys` keys summed over every budget's `max_keys`. Both are required and have no
defaults. Pass clones of one state to
every layer, including layers rebuilt after a configuration reload, so unchanged limits keep their
spent allowance; a changed rate starts a fresh budget. A budget's `max_keys` is fixed when it is
first created, so changing only `max_keys` keeps the existing bound; change the limit's name or rate
to apply a new one. Global limits go to a check service such as
`RedisGlobalCheck` in one batch per request. When it cannot answer, each limit's `on_unavailable`
policy decides. Use `NoStore` when every limit is local.

Rendered through `apollo-errors`, an exhausted caller allowance is a 429 and an exhausted service
capacity or unavailable store is a 503, with `Retry-After` in whole seconds for exhausted budgets.
