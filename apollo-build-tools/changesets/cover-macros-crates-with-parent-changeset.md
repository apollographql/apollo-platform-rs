---
type: fix
description: a changeset in the parent crate now covers its `-macros` proc-macro crate
---

`check pr` already accepted a changeset in `foo` for a change to the proc-macro crate `foo-derive` or `foo-macro`. It now does the same for `foo-macros`, such as `apollo-opentelemetry-macros` and `apollo-configuration-macros`, instead of failing with "Missing changeset files" for the macros crate. A changeset placed inside a `-macros` crate is now reported as misplaced, as it already was for the other two suffixes.
