---
type: fix
description: stop secrets leaking into parse diagnostics through the source snippet and schema-validation messages
---

A configuration error printed the document around it, and that snippet showed whatever happened to be nearby — including the value of a `Redacted<T>` field a couple of lines up. Given this config:

```yaml
redis:
  password: hunter2
  pool_size: "twenty"
```

the error about `pool_size` used to print the password alongside it:

```
  × "twenty" is not of type "integer"
   ╭─[3:14]
 2 │   password: hunter2
 3 │   pool_size: "twenty"
   ·              ───┬───
   ·                 ╰── "twenty" is not of type "integer"
```

and now prints:

```
  × "twenty" is not of type "integer"
   ╭─[3:14]
 2 │   password: [REDACTED]
 3 │   pool_size: "twenty"
   ·              ───┬───
   ·                 ╰── "twenty" is not of type "integer"
```

An error *about* the secret field also used to quote the value in its own message, because schema validation runs before any field has become a `Redacted<T>` and so had nothing to ask. A password written as a bare number, against a field typed `Redacted<String>`, reported:

```
  × 8675309 is not of type "string"
```

and now reports:

```
  × value failed schema validation (type)
```

A secret written as `${env.VAR}` is left readable, because the document never held the resolved value — the variable's name is what is printed, and that is what you need to see.

Nothing is required to opt in: any field typed `Redacted<T>` is covered.

One limitation is documented rather than fixed: a secret supplied through a YAML anchor is still printed at the anchor. See the crate docs.
