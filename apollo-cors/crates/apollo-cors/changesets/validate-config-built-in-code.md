---
type: fix
description: a CORS config built in code is validated when the layer is created
---

`CorsLayer::new` now applies the same validation rules as `ConfigParser` and panics with the
validation errors if a config breaks them. Before, a `CorsConfig` built or changed in code skipped
those rules, so a policy could, for example, allow credentials together with any origin, which
browsers reject.

Configs read with `ConfigParser` have already passed validation, so they behave as before.
