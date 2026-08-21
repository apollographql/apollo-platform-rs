---
type: feat
description: read individual validation failures with `ValidationErrors::messages`
---

`ValidationErrors::messages` reports each failure on its own — the pointer to the value that
broke a rule, the rule, and its help text — so a host that deserializes configuration through
its own system can read which value broke what without a YAML document to render a diagnostic
against.

`ValidationErrors::reported` hands back each failure as the diagnostic the rule reported, so a
caller can downcast one it raised itself and act on it rather than only render it.

A failure reported against a value with no YAML behind it no longer renders an empty snippet
frame; it renders as the message alone. `ErrorCollector::span_in_source` reports the location the
same way for a rule reporting its own diagnostic: `None` where `span` falls back to the start of
the document, for a label the diagnostic can leave absent.

The docs for `validate` now state that it runs the rules written as `Validate` implementations
only; constraints expressed in the JSON schema — `range`, `length`, `pattern`, unknown fields,
missing required values — need a JSON instance to check against and pass unchecked.
