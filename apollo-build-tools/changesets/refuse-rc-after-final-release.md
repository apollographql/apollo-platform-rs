---
type: fix
description: refuse to create an RC once the final release is merged or tagged
---

`release rc-create` now stops before changing anything when the release's final PR has been merged or a final tag for one of its crates already exists. The error names the merged PR or the existing tag.
