---
type: feat
description: check a `serde_json::Value` against a configuration type with `parse_json`
---

`parse_json` checks a JSON value against a configuration type's schema and its validation rules,
then deserializes it — everything `parse_yaml` checks, for a host that deserializes configuration
through its own system rather than from a document.

Unlike `validate`, the constraints expressed in the JSON schema are checked: `range`, `length`,
`pattern`, and unknown fields. A constraint is checked against the value given, so a field the
value leaves out is taken at its default without being checked against one.

A `null` value is read as the empty object rather than rejected, so an absent configuration section
parses to every default; the custom validation rules still run on the result. A host that would
rather hear about a missing section should check for it before calling.

Failures render as messages alone, since there is no document to point into. `${env.…}` expansion
is not run.
