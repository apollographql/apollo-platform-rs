---
type: refactor!
description: remove apollo-errors-core crate and inline into apollo-errors
---

The `apollo-errors-core` crate has been removed and its functionality inlined directly into `apollo-errors`. This simplifies the crate structure by eliminating an internal dependency while maintaining the same public API.

```toml
[dependencies]
apollo-errors = "0.0.2"
```
In addition, many public types have been moved to private reducing the public API surface to a bare minimum.
Users that were using `apollo_errors::*Metadata*` types and `error_metadata()` fn should migrate to:

* `error_catalog()`
* `ErrorFieldMetadata`
* `ErrorMetadata`
* `ErrorVariantMetadata`

