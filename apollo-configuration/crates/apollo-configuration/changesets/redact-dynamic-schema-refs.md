---
type: fix
description: reject duplicate anchors reachable only through a schema reference
---

A supplied schema that gave two locations the same `$anchor` or `$dynamicAnchor` name was already
rejected when both locations sat under keywords the draft recognizes. A location nested under a
custom keyword, and reached only through a `$ref` or `$dynamicRef`, was not checked, so a secret
anchor there could lose to a public one of the same name and print the value in diagnostics. Such
schemas are now rejected as invalid too.

A schema node whose references resolve only partially, such as a `$ref` that resolves beside a
`$dynamicRef` that does not, is now rejected as invalid rather than checked incompletely. A lone
unresolved reference keeps its existing behavior.

`$dynamicRef` is now followed for secret marking only in draft 2020-12 schemas, and
`$recursiveRef` only in draft 2019-09 schemas, matching how those drafts validate. In other drafts
those keywords are ordinary data.
