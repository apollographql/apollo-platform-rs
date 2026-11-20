---
type: docs
description: check the release app's permissions before Release Ship publishes
---

The `Release Ship` workflow's new **Check Release App Permissions** job asks for the
release app's token with Checks: write, Contents: write, Pull requests: write and
Commit statuses: read. GitHub refuses the token when the app's installation lacks
one of them, so the release stops before any tag is pushed. Before, it failed at the
merge-back step after the release was published. The book's Permissions section now
describes the release app and these permissions; it no longer says releases use
`GITHUB_TOKEN`.
