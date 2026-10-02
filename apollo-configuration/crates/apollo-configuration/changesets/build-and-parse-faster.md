---
type: perf
description: build parsers for large schemas faster, and parse valid documents faster
---

Building a `ConfigParser` now takes time in proportion to the size of its schema. For a schema of
around 400 KB, a release build of the parser takes about 5 ms instead of 16 ms. Parsing a document
that has no errors also skips finding its secret values, which only diagnostics need.
