---
type: feat!
description: Report error location when value fails to deserialize
---

One of the error cases when parsing a YAML configuration is a failure to deserialize a field value
with `serde`. Unlike other error cases, this previously reported an error without location
information. Now serde deserialization errors also point to the location in the YAML source where
the offending value was found.

**Breaking**: the shape of the `ConfigError` enum has changed.
