---
type: fix
description: refuse YAML with exponentially nested aliases within milliseconds
---

`ConfigParser::parse_yaml` used to spend time and memory that grew tenfold with each level of
nesting before refusing a document whose aliases nest exponentially (a "billion laughs"
document), so a few hundred bytes of YAML could take minutes and exhaust memory. Such documents
are now refused within milliseconds with `repetition limit exceeded`, and the error gives the
line and column of the alias that crosses the limit.

Documents that loaded before still load: the limit is unchanged, and aliases may still expand to
about 100 times the document's own size.
