---
type: fix
description: keep hand edits to CHANGELOG.md when new changesets reach a prep branch
---

When a release branch brings new changesets to its prep branch, `release ci prep` now adds only the new entries to the release's section of `CHANGELOG.md` and leaves the rest of the file as it was. Before, it rebuilt the whole file, which dropped intro text, code blocks, quotes, HTML and custom sections, flattened lists in older releases, and skipped a new entry whose description appeared inside an existing one.
