---
type: refactor!
description: remove `HeaderName` and `Method` types in favour of shared types from `apollo-configuration`

---

`apollo_cors::HeaderName` and `apollo_cors::Method` have been removed from the public API. Use `apollo_configuration::types::HeaderName` and `apollo_configuration::types::Method` instead.