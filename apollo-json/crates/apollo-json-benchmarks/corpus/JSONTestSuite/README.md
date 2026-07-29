# JSONTestSuite (vendored)

Vendored copy of the parsing and transform test corpora from
<https://github.com/nst/JSONTestSuite>, MIT licensed (see `LICENSE`).

- Upstream commit: `1ef36fa01286573e846ac449e8683f8833c5b26a`
- `test_parsing/` — 318 cases. Filename prefix encodes the expectation:
  `y_` must parse, `n_` must be rejected, `i_` is implementation-defined.
- `test_transform/` — 22 cases exercising round-trip edge cases (number
  precision, duplicate keys, key ordering, exotic escapes).

Only the two corpus directories and the license are vendored; upstream's
parser harnesses and result artifacts are not. To refresh, re-copy the two
directories from a newer upstream commit and update the commit hash above
and the counts asserted in `src/corpus.rs`.
