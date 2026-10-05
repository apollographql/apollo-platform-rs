---
type: perf
description: build parsers for large schemas faster, and parse valid documents faster
---

Building a `ConfigParser` now takes time in proportion to the size of its schema. In release
builds, a parser for a schema of around 400 KB builds in about 5 ms instead of 17 ms. Parsing a
document that has no errors also skips finding its secret values, which only diagnostics need.
