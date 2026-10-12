---
type: fix!
description: reject a schema whose anchor name is reused at a location reached only through a reference
---

`ConfigParser::builder().build()` now returns `invalid_schema` when two locations in one schema
resource use the same anchor name and one of them sits under a custom keyword reached through
`$ref` or `$dynamicRef`. The same applies to two fragment-only ids such as `"$id": "#Name"` in
draft 4, 6 and 7 schemas. A reference to that name could pick either location, so a value marked
`x-apollo-secret` at one of them could be printed in a diagnostic.

**Migration:** rename one of the anchors, or give the two locations different `$id`s.

`$dynamicRef` is now followed for redaction only in draft 2020-12 schemas, and `$recursiveRef`
only in draft 2019-09 schemas, matching validation. In other drafts the validator ignores these
keywords, and so does redaction.
