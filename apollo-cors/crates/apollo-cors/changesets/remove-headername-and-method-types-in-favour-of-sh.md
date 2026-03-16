---
type: refactor!
description: remove `HeaderName` and `Method` types in favour of shared types from `apollo-configuration`

---

`apollo_cors::HeaderName` and `apollo_cors::Method` are now reexports of `apollo_configuration::types::HeaderName` and `apollo_configuration::types::Method`.