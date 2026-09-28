---
type: feat
description: implement `Configuration` for `()`
---

Code that is generic over `Configuration` can now use `()` for a component that takes no settings.
A `()` field accepts an absent or `null` value and rejects any other value, such as `{}`.
