---
type: fix
description: locate custom validation errors using Serde field and variant names
---

Custom validation errors now point at values whose keys use Serde's `rename`, `rename_all`,
or `rename_all_fields` attributes. Split renames use the `deserialize` name. An enum variant's
`rename_all` takes precedence over the enum's `rename_all_fields`; a field's `rename` overrides
both. Fields without a rename rule use their Rust identifiers unchanged.

You can also put `#[serde(...)]` attributes on a `#[configuration]` struct without a
"derive helper attribute is used before it is introduced" compilation error.
