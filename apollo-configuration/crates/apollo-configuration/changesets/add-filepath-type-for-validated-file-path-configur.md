---
type: feat
description: add `is_file`, `is_dir`, `non_empty`, and `has_extension` validators for `std::path::PathBuf` configuration fields
---

Adds composable path validators for `std::path::PathBuf` configuration fields:

- `is_file` — path exists and is a regular file (not a directory or special device)
- `is_dir` — path exists and is a directory
- `non_empty` — file exists and contains at least one byte
- `has_extension(ext)` — path has the given file extension (factory, returns a validator)

`std::path::PathBuf` and `std::path::Path` now implement `Validate` (no-op by default) and can
be used directly as configuration field types. Validation is opt-in:

```rust
#[config(required, validate = all!(is_file, has_extension("pem")))]
certificate: std::path::PathBuf,
```
