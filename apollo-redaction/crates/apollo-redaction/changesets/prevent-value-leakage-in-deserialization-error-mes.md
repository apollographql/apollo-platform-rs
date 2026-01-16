---
type: fix!
description: prevent value leakage in deserialization error messages
---

When deserializing a `Redacted<T>` value fails, the error message now only states `failed to parse 'X'`. This ensures no leakage of sensitive data in error messages.

This is a breaking change because code that relied on inspecting the underlying deserialization error will now only see the generic message.