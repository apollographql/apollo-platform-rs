---
type: feat
description: add config attribute support for enum variants
---

Enum variants now support the full range of `#[config(...)]` attributes:

- `#[config(default)]` on variants to set the default enum value
- Field-level attributes on struct variant fields: `default`, `required`, `pattern`, and other validation attributes

This enables rich configuration patterns like defaulting to a specific variant with pre-configured field values, marking certain fields as required, and applying validation rules to variant fields.