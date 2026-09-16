---
type: fix
description: reject schemas whose `$id` values resolve to the same URI
---

A schema that declared the same resolved `$id` in two places was accepted, and
a `$ref` to that URI picked one of them arbitrarily. Keywords on the copy that
lost — including the annotation that marks a field secret — were read from
neither, so a secret could be printed in the clear in a validation diagnostic.

Such a schema is now refused with an `invalid_schema` error naming the URI that
two resources claim. Give each resource an `$id` that resolves to a distinct
URI, or nest them so their scopes differ.

The same `$id` text in two scopes is still fine, since the enclosing `$id`
values make the resolved URIs differ.
