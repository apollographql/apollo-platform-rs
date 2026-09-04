---
type: fix
description: an error about a SigV4 configuration value set outside the document no longer points at the first line of the file
---

A configuration value written by an environment variable or a command-line flag never appeared in
the document, so there is no line to label. That previously produced an empty span at byte 0, and
an error about such a value pointed at the first character of a file that says nothing about it.

Validation errors now attach to the field they describe (`service_name`, `body_signing`,
`chunk_size`, `threshold`). When that field was injected, the diagnostic names the environment
variable or flag that supplied the value instead of pointing at the start of the YAML.
