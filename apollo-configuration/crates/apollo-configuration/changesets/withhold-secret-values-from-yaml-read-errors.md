---
type: fix
description: keep secret values out of YAML read error messages
---

When `ConfigParser::parse_yaml` could not read a value, the error message could quote it. For
example, `password: !!int hunter2` failed with `invalid value: string "hunter2", expected an
integer`, even when `password` is a `Redacted<T>` field or marked `x-apollo-secret: true` in a
supplied schema. The same happened with `!!bool`, `!!float` and `!!null` tags.

When the value is secret, the message now gives only its position:
`failed to read value at line 1 column 11 (message withheld: the value is secret)`. The
attached snippet still shows the value as `[REDACTED]`. Errors at other values keep their
message unchanged.

A single value written where a list or map of secrets is expected is now treated as a secret
too. For `tokens: Vec<Redacted<String>>`, both `tokens: !!int hunter2` and `tokens: hunter2`
used to show `hunter2` in the message and the snippet; now neither does. A value written where a
struct with a secret field is expected stays visible, because it can't be that field's value. So
does a value that another alternative accepts: with `#[serde(untagged)] enum OneOrMany {
One(String), Many(Vec<Redacted<String>>) }`, `v: public-visible` is read as a public `One`. An
alternative accepts a value only when the value is valid against it: with
`enum Keys { Enabled(bool), List(Vec<Redacted<String>>) }`, `keys: false` stays visible but
`keys: hunter2` is hidden, and a unit enum accepts only its variant names.

A secret written inline, such as `password: {a: hunter2}`, is now replaced up to its closing
bracket. The snippet used to read `password: [REDACTED]}`; it now reads `password: [REDACTED]`.

**If your configuration has any secret field** (any `Redacted<T>`, or `x-apollo-secret: true` in
a supplied schema), a document that repeats a key or holds more than one document no longer
quotes keys or values in its read error. This applies to every value in such a document, public
ones included. A repeated key fails with `a key is repeated at line L column C (key withheld: the
document may hold secret values)` instead of `duplicate entry with key "a"`; other errors fail
with `failed to read value at line L column C (message withheld: the document may hold secret
values)`. For a repeated key, the line and column are where the mapping that repeats it starts,
not where the key is repeated. They are left out when that mapping starts at the very top of the
file, or when the error has no position.
Configurations with no secret field keep the full message.
