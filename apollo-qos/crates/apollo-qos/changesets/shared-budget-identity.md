---
type: feat
description: add store check types and versioned keys for shared rate-limit budgets
---

The new `rate_limit::store` module defines what a shared store receives and returns. A
`LimitCheck` identifies one budget by mode (enforce or observe), scoped limit name, optional key
prefix, rate and client key. A check service answers a batch of checks with one
`Result<Decision, StoreError>` per check, in request order. A `Decision` admits or rejects and
reports the whole requests remaining, the time until the full allowance returns and, on
rejection, the time until one more request could be admitted. Decisions are exact: repeated
admissions never accumulate rounding error.

A rate deserialized without `apollo-configuration`'s validation is checked when a `LimitCheck`
is built, and an out-of-bounds rate is refused with an error before any store is contacted.

Budgets are stored under versioned `rl1` keys that encode every identity part reversibly, so
distinct identities never collide and equivalent rates such as `1s` and `1000ms` share a budget.
Enforced and observed budgets never share state. Only the client key selects the Redis Cluster
slot, so changing a limit's name, prefix, rate or mode moves it to a new budget in the same slot.
