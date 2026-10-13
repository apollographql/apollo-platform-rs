---
type: fix!
description: reject custom schemas that use the same `#Name` id twice
---

`ConfigParser::builder().build()` now returns an `invalid_schema` error when a custom schema
written for an older JSON Schema draft (4, 6 or 7) gives two parts the same `"$id": "#Name"`
(`"id": "#Name"` in draft 4). A reference to that name could pick either part, so a value marked
secret could appear in an error message.

**Migration:** rename one of the two ids and update the references to it.

Error messages also stop hiding a value reached only through `$dynamicRef` or `$recursiveRef` in
schema drafts where validation ignores those keywords.
