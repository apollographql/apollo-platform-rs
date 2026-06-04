---
type: fix
description: wire recovery_ttl config to readiness indicators in the builder
---

`HealthEndpointsConfig::recovery_ttl` was parsed from config but never applied to
readiness indicators. Indicators now auto-recover after the configured duration.
