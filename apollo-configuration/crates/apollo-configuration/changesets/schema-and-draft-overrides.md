---
type: feat
description: let a caller supply its own JSON Schema and pin the validation draft, instead of only the schema `parse_yaml` generates and the draft it auto-detects
---

`ParseYamlOptions::schema` validates against a schema you supply, in place of the one generated from your configuration type. Use it to patch the generated schema before validation — for example, adding `additionalProperties: false` to a top-level type that flattens another struct, where serde does not allow combining `#[serde(flatten)]` with `deny_unknown_fields`.

`ParseYamlOptions::draft` pins the JSON Schema draft validation uses, in place of the draft `parse_yaml` would otherwise detect from the schema's `$schema` keyword.

A schema passed to `ParseYamlOptions::schema` that fails the JSON Schema meta-schema check now returns `ConfigError::InvalidSchema` instead of panicking.
