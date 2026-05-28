---
type: feat
description: add HealthEndpointsConfig for YAML-driven probe configuration
---

Services can now configure the health probe service via a `healthcheck:` YAML block.
`HealthEndpointsConfig` exposes a `recovery_ttl` (how long a readiness indicator stays
unhealthy before auto-recovering; human-readable, e.g. `30s`) and a `paths` section
that controls the URL paths served by the three probe endpoints. All fields have
sensible defaults and support `${env.VAR_NAME}` substitution.
