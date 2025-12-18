---
type: fix!
description: use snake_case field names in JSON and GraphQL output
---

Extension field names in JSON and GraphQL output now use their original Rust snake_case names
instead of being converted to camelCase.

## Migration

If you rely on field names in error output, update your code to use snake_case:

Before:
```json
{
  "error": "config::invalid_port",
  "message": "Invalid port",
  "configFile": "/etc/config.toml"
}
```

After:
```json
{
  "error": "config::invalid_port",
  "message": "Invalid port",
  "config_file": "/etc/config.toml"
}
```
