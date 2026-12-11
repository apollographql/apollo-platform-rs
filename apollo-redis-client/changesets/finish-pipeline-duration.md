---
type: fix
description: record completed pipeline outcomes correctly
---

Completed pipelines previously recorded `error.type=aborted` on
`db.client.operation.duration`, even when they succeeded. Successful pipelines
now omit `error.type`; failed pipelines report their error classification, such
as `ResponseError`, `Io`, or `Timeout`. `aborted` is reserved for pipelines
cancelled before completion.

Dashboards and alerts based on `error.type` may report lower pipeline error rates
after upgrading because successful operations are no longer counted as errors.
