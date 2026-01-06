---
type: chore
description: remove circular dev-dependency on apollo-errors
---

The derive crate no longer depends on apollo-errors for testing, breaking a circular dependency between the two crates.