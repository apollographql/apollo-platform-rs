---
type: fix!
description: format span status without debug noise
---

The `status` field in serialized spans previously used Rust's `Debug` format, producing output like `Error { description: "..." }`. It now produces clean, human-readable strings: `"Unset"`, `"Ok"`, `"Error"`, or `"Error: <description>"`.

Migration: if you have snapshot tests asserting on serialized span output, update expected `status` values to match the new format.