---
type: fix
description: name injected SigV4 configuration sources in validation errors
---

Errors involving `service_name`, `body_signing`, `chunk_size`, and `threshold` name the
environment variable or CLI flag that supplied an invalid override.
