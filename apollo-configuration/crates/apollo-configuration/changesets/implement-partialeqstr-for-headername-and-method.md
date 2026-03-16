---
type: feat
description: implement `PartialEq<str>` for `HeaderName` and `Method`
---

Allows comparing `HeaderName` and `Method` values directly against string slices without needing to convert first.