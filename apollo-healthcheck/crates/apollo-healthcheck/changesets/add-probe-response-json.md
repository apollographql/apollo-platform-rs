---
type: feat
description: probe endpoints return a structured JSON body
---

Probe endpoints now respond with a JSON body that names each indicator and reports its state as `"healthy"` or `"unhealthy"`. Unhealthy indicators include the reason and the time they turned unhealthy. The startup latch is reported as `"pending"` until it turns healthy. Endpoints return status code 503 when any indicator is unhealthy, 200 otherwise.
