---
type: fix
description: highlight invalid YAML values when configuration fields are renamed
---

Custom validation errors now highlight the offending YAML value when you rename fields or
enum variants with Serde's `rename`, `rename_all`, or `rename_all_fields` attributes.

You can also use `#[serde(...)]` attributes on `#[configuration]` structs, including
`#[serde(rename_all = "camelCase")]` to accept camelCase YAML keys.
