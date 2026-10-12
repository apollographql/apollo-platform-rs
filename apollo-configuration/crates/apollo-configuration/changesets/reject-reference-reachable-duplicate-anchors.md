---
type: fix!
description: reject more schemas that give two locations the same anchor name
---

`ConfigParser::builder().build()` now returns `invalid_schema` when two locations in one schema
resource use the same anchor name and one of them sits under a custom keyword reached through
`$ref` or `$dynamicRef`. In draft 4, 6 and 7 schemas, two locations that use the same
fragment-only id, such as `"$id": "#Name"` (`"id"` in draft 4), are now rejected wherever they
appear, including two plain `definitions` entries. A reference to that name could pick either
location, so a value marked `x-apollo-secret` at one of them could be printed in a diagnostic.

**Migration:** rename one of the anchors or fragment-only ids and update the references to it, or give the two locations different `$id`s.

`$dynamicRef` is now followed for redaction only in draft 2020-12 schemas, and `$recursiveRef`
only in draft 2019-09 schemas, matching validation. In other drafts the validator ignores these
keywords, and so does redaction.
