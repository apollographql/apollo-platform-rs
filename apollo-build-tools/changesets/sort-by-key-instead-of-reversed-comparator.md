---
type: chore
description: sort by key instead of a reversed comparator
---

Three descending sorts used a hand-written comparator. A newer clippy flags these as
`unnecessary_sort_by`, which failed `just ci` on `main` for anyone on that toolchain. They now
sort by a `Reverse` key. The orders are unchanged.
