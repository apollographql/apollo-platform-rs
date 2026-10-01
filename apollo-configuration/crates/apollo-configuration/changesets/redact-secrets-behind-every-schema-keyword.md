---
type: fix
description: redact secrets behind every schema keyword and under non-string keys
---

Diagnostics for an invalid document printed a secret in full when a supplied schema reached its
`x-apollo-secret` mark through `if`/`then`/`else`, `dependentSchemas`, `dependencies`, a keyword
beside a `$ref`, or `$dynamicRef`/`$recursiveRef`. Such secrets are now redacted from both the
source snippet and the error message. A value reached through an unsupported schema keyword,
such as `not` or `propertyNames`, is redacted in full. Values outside that node remain visible;
if the affected node is the document root, the entire document is hidden.

A value under a mapping key that is not a string, such as `1` or `~`, is now redacted when the
schema marks a value there secret. This also applies to generated schemas. Generated schemas
otherwise keep their public values visible in diagnostics.
