---
type: feat
description: support `Box<dyn Error + Send + Sync>` in `#[source]` fields
---

The derive macro now correctly boxed trait objects as error sources.