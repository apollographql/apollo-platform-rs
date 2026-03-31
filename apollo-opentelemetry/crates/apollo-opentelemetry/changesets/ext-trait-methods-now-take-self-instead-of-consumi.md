---
type: feat!
description: ext trait methods now take `&self` instead of consuming `self`
---

`HistogramExt`, `CounterExt`, and `UpDownCounterExt` methods now borrow
the instrument instead of consuming it, allowing the instrument to remain
usable while a guard is alive and enabling multiple guards to be created
from the same instrument.

Migration: remove any `.clone()` calls added to work around the previous
ownership requirement. Calls via fully-qualified syntax
(`HistogramExt::record_on_drop(histogram, ...)`) must be updated to
pass a reference instead.