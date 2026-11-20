---
type: fix
description: publish release candidates under their `-rc` version
---

`release ci crates-publish` now logs, and checks crates.io for, the version in each crate's Cargo.toml. On an RC branch that is `X.Y.Z-rc.N`, so an RC is no longer skipped because its final version is already published, and a re-run skips an RC that is already published instead of trying to publish it again.
