---
type: feat!
description: read whole-value expansions at untyped fields as YAML scalars
---

A whole-value reference such as `page_size: ${env.PAGE_SIZE}` now produces the value the same
text would produce if written directly in the YAML, when the schema places no constraint on the
field. With `PAGE_SIZE=50` a `serde_json::Value` field or a free-form map value receives the number
`50` instead of the string `"50"`. `false` becomes a boolean and `~`, `null` or an empty value
becomes null. Text YAML reads as a string, such as `0042` or `yes`, stays a string.

Where the schema allows several scalar types, such as `["string", "integer"]` or an untagged enum
of an integer and a string, the text is read the same way only when YAML reads it as one of those
types: `42` becomes the number `42`, while `true`, `1.5`, `~` or an empty value stay strings.

Fields declared as integers, numbers, booleans or strings behave as before, and partial
substitutions such as `http://${env.HOST}:4000` stay strings. The expanded text also stays a string
where the schema constrains the field with keywords expansion does not interpret, such as `not`,
`if`/`then`/`else`, `unevaluatedProperties`, `$dynamicRef`, or an `enum` or `const` without a
`type`. Schema validation checks it as before, so a value outside an untyped `enum` is reported as
a validation error.

Map values described only by `patternProperties`, as for a map with integer keys, now convert to
the value type the map declares, as other typed map values already did.

**Migration:** a field that must receive the expanded text should declare the `string` type.
