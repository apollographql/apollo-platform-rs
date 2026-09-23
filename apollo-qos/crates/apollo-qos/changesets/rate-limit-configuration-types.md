---
type: feat
description: add reusable local and global rate-limit configuration types
---

The new `rate_limit::config` module provides configuration types that applications embed in their
own YAML, parsed and validated through `apollo-configuration`:

```yaml
limits:
  per_account:
    mode: observe            # optional; omitted means enforce
    global:
      max: 1000              # burst: 1 through 1000000
      per: 1s                # full refill: whole microseconds, at most 24h
      key_prefix: v2         # optional, at most 256 bytes
      on_unavailable:        # required: allow, deny, or a local fallback
        local:
          max: 3000
          per: 60s
          max_keys: 100000
```

Each entry sets exactly one of `local` (which requires `max_keys`) or `global` (which requires
`on_unavailable`). `max` multiplied by `per` in microseconds may not exceed 2^52-1. `StateLimits`
describes the per-mode bounds on retained rate-limit state and has no defaults. Validation errors
name the offending field. `RateConfig::new` applies the same bounds to programmatically built rates.
