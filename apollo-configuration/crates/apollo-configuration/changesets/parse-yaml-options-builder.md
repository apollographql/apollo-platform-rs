---
type: feat!
description: configure YAML parsing through ParseYamlOptionsBuilder
---

Move `add_variables`, `inject`, `schema` and `draft` to `ParseYamlOptionsBuilder`.
Call `build()` before parsing:

```rust
use apollo_configuration::ParseYamlOptions;
use apollo_configuration::expansion::{EnvVariables, FileVariables};

let options = ParseYamlOptions::builder()
    .add_variables(EnvVariables)
    .add_variables(FileVariables)
    .build();
```

Default options and an empty builder perform no expansion. Add providers explicitly to
enable it. Repeated `add_variables` and `inject` calls append entries; `schema` and `draft`
replace the previous value.
