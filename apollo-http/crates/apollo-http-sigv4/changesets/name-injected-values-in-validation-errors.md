---
type: fix
description: name injected SigV4 configuration sources in validation errors
---

Validation errors for `service_name`, `body_signing`, `chunk_size`, and `threshold` identify
the affected fields. For injected values, diagnostics name the environment variable or
command-line flag that supplied them.
