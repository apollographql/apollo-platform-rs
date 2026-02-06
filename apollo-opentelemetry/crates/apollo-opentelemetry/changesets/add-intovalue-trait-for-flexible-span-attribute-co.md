---
type: feat
description: add ToValue trait for flexible span attribute conversion
---

Introduces the `ToValue` trait for converting types into OpenTelemetry attribute
values, with built-in support for primitives, `Option<T>`, and common HTTP/gRPC types.

Key improvements:
- Span and event attributes now support `Option<T>` - `None` values are automatically
  skipped rather than causing errors
- The `?` operator can be used in attribute expressions for optional chaining
  (e.g., `"user.name" = request.user?.name`)
- New feature flags `http` and `grpc` enable `ToValue` implementations for
  `http::Method`, `http::StatusCode`, `tonic::Code`, `tonic::Status`, and metadata types
