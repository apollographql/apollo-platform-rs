---
type: feat
description: implement `FromStr` for `Redacted<T>`
---

`Redacted<T>` can now be parsed from a string if the underlying type `T` implements `FromStr`.
