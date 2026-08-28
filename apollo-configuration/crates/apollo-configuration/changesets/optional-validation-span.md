---
type: fix!
description: return `None` from `ErrorCollector::span` when there is nothing to point at
---

`ErrorCollector::span` now returns `Option<miette::SourceSpan>`. It is absent when there is
nothing to point at: the configuration did not come from a document, or the value took its
default and so never appeared in one. It previously returned an empty span in those cases, which
drew a caret at the start of the document.

**Migration:** a rule that labels its own diagnostic should leave the label off when the span is
absent. `report_simple` already does this for you.

```rust
let labels = [(errors.nest("port").span(), "reserved")]
    .into_iter()
    .filter_map(|(span, label)| Some(miette::LabeledSpan::at(span?, label)))
    .collect::<Vec<_>>();
```
