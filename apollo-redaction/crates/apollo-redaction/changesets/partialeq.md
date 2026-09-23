---
type: feat
description: implement `PartialEq` and `Eq` on redacted values
---

`Redacted<T, R>` now implements `PartialEq` and `Eq` if the `T` supports it.

Only the inner value is compared. The redaction strategy is not considered.
