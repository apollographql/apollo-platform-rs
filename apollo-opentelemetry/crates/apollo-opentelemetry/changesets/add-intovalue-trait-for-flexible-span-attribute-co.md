---
type: feat
description: add IntoValue trait for flexible span attribute conversion
---

Introduces the `IntoValue` trait for converting types into OpenTelemetry attribute
values, with built-in support for primitives, `Option<T>`, and common HTTP/gRPC types.

Key improvements:
- Span and event attributes now support `Option<T>` - `None` values are automatically
  skipped rather than causing errors
- The `?` operator can be used in attribute expressions for optional chaining
  (e.g., `"user.name" = request.user?.name`)
- New feature flags `http` and `grpc` enable `IntoValue` implementations for
  `http::Method`, `http::StatusCode`, `tonic::Code`, `tonic::Status`, and metadata types
- Custom types can implement `IntoValue` using the `impl_into_value!` macro