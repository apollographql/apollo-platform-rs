---
type: chore
description: inherit quanta from workspace dependencies
---

No user-visible change. The `quanta` crate is now inherited from the workspace's
centralized dependency entry rather than declared per-crate. Version and behaviour are
unchanged.
