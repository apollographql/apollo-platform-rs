---
type: feat
description: support custom JSON Schemas and explicit validation drafts
---

Use `ParseYamlOptions::schema` to supply a JSON Schema for configuration validation. Start with `export_json_schema::<T>()` and edit the result—for example, add `additionalProperties: false` to reject unknown fields on a type using `#[serde(flatten)]`. Preserve the generated `x-apollo-secret: true` annotations so diagnostics redact secret values.

Use `ParseYamlOptions::draft` to select a JSON Schema draft, overriding the schema's `$schema` declaration. Values must still deserialize into your configuration type and pass its custom validation.

Invalid supplied schemas and validator construction failures return `ConfigError::InvalidSchema`.
