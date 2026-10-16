---
type: fix
description: refuse to create an RC once the final release is merged or tagged
---

`release ci rc-build` now stops before changing anything when the release's prep PR has been merged or a final tag for one of its crates already exists. The error names the merged PR or the existing tag.
