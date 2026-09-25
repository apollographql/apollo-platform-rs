---
type: feat!
description: read whole-value expansions at untyped fields as YAML scalars
---

A whole-value reference such as `page_size: ${env.PAGE_SIZE}` now produces the value the same
text would produce if written directly in the YAML, when the schema declares no type for the
field or allows several scalar types. With `PAGE_SIZE=50` a `serde_json::Value` field or a
free-form map value receives the number `50` instead of the string `"50"`. `false` becomes a
boolean and `~`, `null` or an empty value becomes null. Text YAML reads as a string, such as
`0042` or `yes`, stays a string.

Fields declared as integers, numbers, booleans or strings behave as before, and partial
substitutions such as `http://${env.HOST}:4000` stay strings.

**Migration:** a field that must receive the expanded text should declare the `string` type.
