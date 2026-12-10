---
type: fix
description: rate limit and circuit breaker configs built in code are validated when the layer is created
---

`RateLimitLayer::new`, `RateLimitLayer::with_key` and `CircuitBreaker::new` now apply the same
validation rules as `ConfigParser` and panic with the validation errors if a config breaks them.
Before, a `RateLimitConfig` or `CircuitBreakerConfig` built or changed in code skipped those rules:
a rate limit with a `period` × `limit` over about 292 years panicked or enforced the wrong limit
on a later request, and a zero `period` panicked without naming the key.

Configs read with `ConfigParser` have already passed validation, so they behave as before.
