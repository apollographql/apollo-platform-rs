---
type: fix
description: mark TLS certificate and proxy URL fields as secret in the generated JSON Schema
---

The client certificate, private key, CA bundle, and outbound proxy URL are now marked secret in the exported JSON Schema. A diagnostic for one of these fields no longer shows the raw value in its snippet. The proxy URL gets its own schema definition rather than sharing the plain URL type's.
