---
type: feat!
description: add FieldCase, CodeCase, FormatConfig and pre-computed case variants to metadata
---

`FieldMetadata` and `RegularVariantMetadata` now carry pre-computed `&'static str`
case variants for field names and error codes, with `name_for(FieldCase)` and
`code_for(CodeCase)` accessors. `#[extension]` gains an optional `rename = "..."`
argument as an absolute override for all cases.
