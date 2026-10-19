---
type: feat!
description: make `InMemoryConfig::limit` non-optional
---

The `limit` configuration is no longer nullable.

For application developers:
- `InMemoryConfig::limit` is no longer optional. To use its default value, use `InMemoryConfig::default()`.
  The default is taken from the `DEFAULT_LIMIT` type parameter.

  Before:

  ```rust
  let config = InMemoryConfig::<256> { limit: None };
  ```

  After:

  ```rust
  let config = InMemoryConfig::<256>::default();
  ```

For end users:
- The `limit` option in configuration no longer accepts `null`. To use the default value, omit the field entirely.
