---
type: fix
description: expand numeric and boolean values in nested configuration with allOf schemas
---

Whole-value `${...}` references now expand to numbers and booleans in nested configuration
when the supplied schema wraps a field reference in `allOf`.

This includes Draft 7 schemas with descriptions or defaults alongside field references.
Conflicting or unsupported declared types keep the expanded value as a string.
