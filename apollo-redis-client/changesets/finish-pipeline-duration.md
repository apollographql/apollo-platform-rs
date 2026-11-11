---
type: fix
description: record completed pipeline outcomes correctly
---

Successful pipelines now record `db.client.operation.duration` without an
`error.type` attribute. Failed pipelines retain their error classification;
`error.type=aborted` is reserved for operations dropped before completion.
