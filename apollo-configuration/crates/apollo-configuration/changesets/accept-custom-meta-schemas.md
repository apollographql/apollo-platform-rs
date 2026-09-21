---
type: fix
description: accept a schema that declares a custom meta-schema
---

A `$schema` naming a meta-schema other than the five known drafts left the draft undetermined,
and handing that to the validator aborted the process. Such a schema now builds, validating
against the meta-schema the registry carries, and a draft selected on `ParseYamlOptions` still
overrides whatever the schema declares.
