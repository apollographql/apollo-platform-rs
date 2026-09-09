---
type: fix
description: name injected CORS configuration sources in validation errors
---

CORS validation errors name the environment variable or command-line flag that supplied an
injected value. Labels for injected values are omitted; fields supplied in YAML retain
their document labels.
