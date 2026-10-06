---
type: feat
description: reserve a configuration's rate-limit state before it serves requests
---

`RateLimitState::reserve` checks that a configuration's limits and `state_limits` fit alongside the
state still in use, before the configuration serves requests. A configuration that does not fit
fails with `ReservationError`, and dropping the returned `Reservation` leaves the state unchanged,
so the previous configuration keeps serving. `Reservation::activate` applies the configuration's
`state_limits` and each limit's `max_keys`, keeping spent allowance when `max_keys` grows or
shrinks, and returns a `ConfigurationLease`. While the lease is held, the configuration's limits
keep their state even before their first request.
