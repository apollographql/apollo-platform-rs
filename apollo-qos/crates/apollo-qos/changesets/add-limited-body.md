---
type: feat
description: introduce body size limiting newtype wrapper
---

A new `body_size` module exposes `LimitedBody`, a public `http_body::Body`
wrapper that counts bytes as frames are polled and signals an enclosing
service through a `BodyLimitObserver` the moment a configured byte threshold
is crossed.

`LimitedBody` is the building block used to short-circuit oversized request
bodies with `413 Payload Too Large` without requiring downstream services
to observe and propagate any error. The matching tower `Layer`/`Service`
will be added in a follow-up release.
