---
type: feat
description: add transparent variant support for error enums
---

Error enums can now use `#[error(transparent)]` on variants that wrap other error types. The transparent variant automatically forwards all error trait implementations (Display, source, diagnostic code, help text, HTTP status, and serialization formats) to the inner error type.

The `error_catalog()` function expands transparent variants to include the inner type's variants in the catalog output, providing complete visibility into all possible error codes.