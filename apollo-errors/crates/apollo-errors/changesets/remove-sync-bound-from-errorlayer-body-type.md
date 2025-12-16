---
type: fix
description: remove `Sync` bound and preserve size hints in ErrorLayer
---

The `ErrorLayer` tower middleware no longer requires the response body type to implement `Sync`. This allows the layer to work with body types that are `Send` but not `Sync`, such as those produced by some tower-http middleware.