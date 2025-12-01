---
type: fix
description: always update Cargo.lock during release regardless of crate type
---

Previously, Cargo.lock was only updated when releasing binary crates. This could leave the lockfile out of sync when releasing library-only workspaces. The lockfile is now always updated to reflect version changes during release candidate creation and release updates.