---
type: fix
description: list the conflicting files when a prep branch update can't merge the release branch
---

When `release ci prep` can't merge the release branch into an existing prep branch because both changed the same lines, its error now lists the conflicting files and the commands to merge and push the resolution yourself, then says to re-run the failed run. It aborts the merge and pushes nothing. The `check pr` failure for changesets found on a prep PR no longer says the prep branch must never be edited.
