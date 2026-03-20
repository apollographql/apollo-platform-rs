---
type: fix
description: sort data points for metrics snapshots
---

`assert_metrics_snapshot!()` produces a list of data points in the snapshot content, but this list
was not ordered deterministically. This could cause nondeterministic test failures when using
metrics with varying attributes. Now, these lists are sorted in an unspecified but consistent way
before being serialized.
