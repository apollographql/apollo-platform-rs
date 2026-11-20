---
type: feat
description: reject changesets and release changelogs that would break CHANGELOG.md
---

`check pr --changesets` now rejects a changeset whose body would break the changelog it is
copied into: a code block that is never closed, a Mermaid diagram, or Markdown that renders
differently once the rollup writes it into `CHANGELOG.md`, such as an HTML comment left open
that would swallow the entries after it. Each error names the file and line to fix.

The heading rule now applies at every depth, including inside lists and quotes, and covers
`#` to `####` only: `#####` and `######` headings are allowed, since they sit below the
entry's own `####` heading.

The new `check pr --changelogs` flag applies the code block and Mermaid checks to the
release's section of each `CHANGELOG.md` a release PR changes. Add it to the release PR step
of your PR workflow to catch hand edits on the prep branch.
