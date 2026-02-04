---
type: feat
description: add gRPC metadata types for configuration
---

Adds `MetadataKey` and `MetadataValue` types that wrap tonic's gRPC metadata
types with serde and JSON schema support.

Available behind the `grpc` feature flag (enabled by default).
