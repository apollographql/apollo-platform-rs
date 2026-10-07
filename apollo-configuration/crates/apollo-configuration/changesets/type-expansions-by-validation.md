---
type: feat!
description: type whole-value expansions by the type the schema declares
---

A whole-value reference such as `rate: ${env.RATE}` now takes the type the schema declares at its
position, including through unions. Alternatives that cannot hold the value are left aside, so a
position that is a number or one of a list of named constants receives the number: `RATE=0.5`
gives `0.5`. Where alternatives declare different types, the text stays.

**Migration.** Three cases change the value a configuration receives:

- A position the schema leaves unconstrained, such as a `serde_json::Value` field or a free-form
  map value, receives the YAML value instead of a string. `SIZE=50` arrives as `50` rather than
  `"50"`, `ENABLED=true` as `true`, and an empty or `~` value as `null`. Code that reads such a
  field as a string should accept numbers, booleans and null too, or declare the field as a
  string.
- A boolean field accepts `True` and `TRUE` as well as `true`, and the same forms of `false`.
  `yes`, `on` and `1` remain expansion errors.
- Empty or `~` text at a field that declares a number or boolean and also admits null, such as
  `Option<u32>`, gives `null` instead of an expansion error.

Fields declared as strings keep the expanded text, and other text that does not spell a declared
integer, number or boolean is still an expansion error.
