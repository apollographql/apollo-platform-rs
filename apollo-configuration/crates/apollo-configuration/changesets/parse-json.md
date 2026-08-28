---
type: feat
description: check a `serde_json::Value` against a configuration type with `parse_json`
---

`parse_json` checks a JSON value against a configuration type's schema and its validation rules,
then deserializes it — for a host that deserializes configuration through its own system rather
than from a document.

Unlike `validate`, the constraints expressed in the JSON schema are checked: `range`, `length`,
`pattern`, and unknown fields. A constraint is only checked against a field the value actually
sets. A field the value leaves out takes its default and is not checked at all, so a default that
breaks the field's own constraint comes back unchecked: a `usize` field declared `range(min = 1)`
and left out yields `0`, where setting it to `0` is an error.

A `null` value is read as the empty object rather than rejected, which puts every field in that
position, so an absent configuration section parses to every default. The custom validation rules
still run on the result, so a rule is the place to reject a default a host must not be given. A
host that would rather hear about a missing section should check for it before calling.

Failures render as messages alone, since there is no document to point into. `${env.…}` expansion
is not run.
