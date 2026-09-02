---
type: feat!
description: track provenance for configuration values injected outside the document, so diagnostics on them name the real source instead of pointing at byte 0
---

`ParseYamlOptions::inject` writes values at configuration paths before parsing, as if a caller had set them in the document — for values that come from an environment variable or a command-line flag rather than the YAML text itself. A validation error on an injected value now names its real source; document values keep their existing span-based labels.

Injected values are written before expansion runs, so a `${env.X}` reference inside an injected value still expands. An injection whose path contradicts the document's existing structure is refused rather than silently replacing what's there.

A validation error on an injected value never quotes the value itself, even when the field isn't a secret: an injected value skips the document, so nothing has vetted its content the way a document value's own YAML parsing has.

**Migration:** `ErrorCollector::span` returns `Option<miette::SourceSpan>`. A `#[label]` field it
feeds becomes `Option<SourceSpan>` and renders no label when the value came from outside the
document; anywhere else, take the span with `unwrap_or_default()` to keep today's behaviour.
