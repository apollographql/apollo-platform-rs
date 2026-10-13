---
type: fix!
description: reject draft 4, 6 and 7 schemas that give two locations the same fragment-only id
---

In draft 4, 6 and 7 schemas, `ConfigParser::builder().build()` now returns `invalid_schema` when
two locations in one schema resource use the same fragment-only id, such as `"$id": "#Name"`
(`"id"` in draft 4). Two plain `definitions` entries are enough. A reference to that name could
pick either location, so a value marked `x-apollo-secret` at one of them could be printed in a
diagnostic. Later drafts already rejected a repeated `$anchor` or `$dynamicAnchor` name.

**Migration:** rename one of the fragment-only ids and update the references to it, or move one of the two locations into a schema with its own `$id`.

`$dynamicRef` is now followed for redaction only in draft 2020-12 schemas, and `$recursiveRef`
only in draft 2019-09 schemas, matching validation. In other drafts the validator ignores these
keywords, and so does redaction.
