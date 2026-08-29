---
type: feat
description: return the validated configuration document as JSON, and let a caller reshape the document before validation runs
---

`ParseYamlOptions::parse_with_document` returns the document `parse_yaml` validated, as JSON, alongside the typed result — for a consumer that needs to inspect configuration generically, such as running a set of path-based queries over it, without parsing the text a second time. `Document::secret_paths` names every path in it that a `Redacted` field covers, so a caller walking the document can skip them.

`ParseYamlOptions::transform` runs a document-reshaping hook before injection, expansion, and validation, so a migration from an older configuration format can rewrite the document in place and have its output — not the original text — validated. A value the transform wrote or moved is diagnosed by naming the transform, the same way an injected value names the environment variable or CLI flag that set it, since it has no span in the document to point at.
