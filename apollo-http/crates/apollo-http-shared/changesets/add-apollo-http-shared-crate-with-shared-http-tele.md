---
type: feat
description: add `apollo-http-shared` crate with shared HTTP telemetry primitives

---

New internal crate providing building blocks for HTTP telemetry across Apollo platform crates:

- `CountingBody`: streaming body wrapper that counts bytes in flight and records the total to a histogram on drop, with support for span attributes and protocol version tagging
- `BodySizeGuard`: clonable handle to a deferred histogram recording, allowing both the body and the call site to contribute attributes before the value is recorded
- `ProtocolVersionCell`: write-once cell for tracking the negotiated HTTP protocol version, shared cheaply across clones
- `header_attr`: collects multi-value HTTP headers into OTel array attributes