---
type: feat
description: expand numeric and boolean values using their schema types
---

Whole-value references such as `concurrency: ${env.MAX_CONCURRENCY}` become numbers
or booleans when the schema declares that type. Invalid values produce an expansion
diagnostic identifying the configuration field or injected input.

String fields, partial substitutions such as `prefix-${env.X}`, and ambiguous schema
alternatives preserve the expanded text.
