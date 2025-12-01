---
type: feat
description: add #[from] attribute for automatic From impl generation
---

Fields marked with `#[from]` now automatically generate `From<FieldType>` implementations, similar to thiserror's behavior. This works for both struct and enum errors.

The `#[from]` attribute implies `#[source]`, so the field will also be used for error source chaining. Each struct or enum variant can have at most one `#[from]` field.