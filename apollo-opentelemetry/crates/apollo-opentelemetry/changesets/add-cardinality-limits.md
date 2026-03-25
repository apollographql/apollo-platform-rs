---
type: feat
description: add cardinality_limits to metric readers
---

Metric readers now support `cardinality_limits`, which controls the maximum number of distinct attribute value combinations tracked per instrument. Configurable per instrument kind (`counter`, `gauge`, `histogram`, `observable_counter`, `observable_gauge`, `observable_up_down_counter`, `up_down_counter`) with a `default` fallback of 2000 (the SDK default).
