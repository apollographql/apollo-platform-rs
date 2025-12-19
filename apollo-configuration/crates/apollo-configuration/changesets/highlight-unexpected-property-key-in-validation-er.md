---
type: feat
description: highlight unexpected property key in validation errors
---

When a YAML configuration contains an unexpected property, the error now
highlights the property key name instead of the entire mapping value.
This makes it easier to identify which property needs to be removed.