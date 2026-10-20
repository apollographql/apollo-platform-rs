---
type: fix
description: copy changeset bodies into the changelog exactly as written
---

The changelog rollup now copies each changeset's body as written. Before, it rebuilt the
body and put a list item's paragraphs and code blocks on one line, so a code block inside a
list item left a stray fence that turned the rest of `CHANGELOG.md` into code. Ordered and
nested lists were also flattened and HTML was dropped; they now come through unchanged.
