---
type: fix
description: reject schemas whose `$id` or `$anchor` values name the same location twice
---

A schema that declared the same resolved `$id` in two places, or the same
`$anchor` name twice within one resource, was accepted, and a `$ref` to it
picked one of them arbitrarily. The winning copy's keywords applied, while
keywords on the losing copy — including the annotation that marks a field
secret — were ignored, so a secret could be printed in the clear in a
validation diagnostic.

Such a schema is now refused with an `invalid_schema` error naming the URI or
anchor that two schemas claim. Give each resource an `$id` that resolves to a
distinct URI and each anchor a distinct name, or nest them so their scopes
differ.

The same `$id` or anchor name in two scopes is still fine, since the enclosing
`$id` values make the resolved URIs differ. So is one node spelling a single
name as both `$anchor` and `$dynamicAnchor`.
