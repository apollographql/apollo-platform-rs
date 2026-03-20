---
type: fix
description: fix panic when reading an empty document
---

Previously, providing the empty string to `parse_yaml` caused a panic.
Now it parses as an empty document and returns the default configuration values if possible, or validation errors if the configuration has required fields.
