---
type: fix!
description: replace `PeriodicReader` with `ManualReader` to fix flaky metrics in tests
---

The `PeriodicReader` background thread could fire between the `reset()` and `force_flush()` calls in `collect_metrics()`, causing duplicate metric exports and intermittent test failures.

`ManualReader` collects metrics on demand, eliminating this race condition entirely.