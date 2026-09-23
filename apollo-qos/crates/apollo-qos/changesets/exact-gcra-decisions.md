---
type: feat
description: add an exact GCRA decision function for rate-limit budgets
---

`rate_limit::gcra::decide` checks one budget against a rate at a caller-supplied time and returns
the decision with the state to store. It has no clock or I/O, so it can back an in-memory limiter
or another store's atomic update. Decisions report the whole requests remaining, the time until
the full allowance returns and, on rejection, the time until one more request could be admitted.
The arithmetic is exact: repeated admissions never accumulate rounding error.
