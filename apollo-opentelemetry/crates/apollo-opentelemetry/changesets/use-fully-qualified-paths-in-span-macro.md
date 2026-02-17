---
type: refactor
description: use fully qualified paths in span! macro
---

Removes `use` imports from macro expansion in favor of fully qualified paths,
improving hygiene and avoiding potential name conflicts in user code.