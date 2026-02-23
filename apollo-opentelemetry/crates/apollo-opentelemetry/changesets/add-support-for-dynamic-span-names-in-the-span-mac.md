---
type: feat
description: add support for dynamic span names in the span macro
---

The `span!` macro now accepts expressions (variables, function calls, `format!`, etc.)
in addition to string literals for span names. This enables runtime-determined span names
for use cases like including request IDs or other dynamic identifiers.

When using an explicit scope, wrap expression names in parentheses to disambiguate
from attribute patterns: `span!(scope, (name_expr))`.