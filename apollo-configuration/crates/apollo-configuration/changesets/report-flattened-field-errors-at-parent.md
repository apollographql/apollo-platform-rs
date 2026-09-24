---
type: fix
description: report validation errors in flattened fields at the parent's location
---

A field marked `#[serde(flatten)]` merges its properties into the parent object. Validation
errors from such a field now point at the property in the parent, as written in the YAML
document, instead of at a nonexistent nested key named after the Rust field.
