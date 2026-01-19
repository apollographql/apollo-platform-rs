---
type: fix!
description: prevent value leakage in deserialization error messages
---

When deserializing a `Redacted<T>` value fails, the error message now only states `failed to parse 'X'`. This ensures no leakage of sensitive data in error messages.