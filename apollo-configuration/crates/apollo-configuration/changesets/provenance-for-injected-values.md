---
type: feat!
description: track provenance for configuration values injected outside the document, so diagnostics on them name the real source instead of pointing at byte 0
---

`ParseYamlOptions::inject` writes values at configuration paths before parsing, as if a caller had set them in the document — for values that come from an environment variable or a command-line flag rather than the YAML text itself. A validation error on an injected value now names its real source; document values keep their existing span-based labels.

Injected values are written before expansion runs, so a `${env.X}` reference inside an injected value still expands. An injection whose path contradicts the document's existing structure is refused rather than silently replacing what's there.

Errors this crate builds for an injected value -- schema validation, deserialization, and `ErrorCollector::report_simple` -- withhold the value's own text, even when the field isn't a secret: an injected value skips the document, so nothing has vetted its content the way a document value's own YAML parsing has. A diagnostic you pass to `ErrorCollector::report` is reported as you built it, so keep the value out of its message yourself.

**Migration:** `ErrorCollector::span` returns `Option<miette::SourceSpan>`. A `#[label]` field it
feeds becomes `Option<SourceSpan>` and renders no label when the value came from outside the
document; anywhere else, take the span with `unwrap_or_default()` to keep today's behaviour. For a
multi-label diagnostic, `ErrorCollector::label` pairs the span with its text and yields `None` for
a value with no line to point at, so
`[a.label("…"), b.label("…")].into_iter().flatten().collect()` builds the label list.
