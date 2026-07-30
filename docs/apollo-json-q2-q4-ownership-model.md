# apollo-json ownership and mutation model: measurements and decisions

Status: spike outcome for Q2–Q4 of
[apollo-json-requirements.md](./apollo-json-requirements.md). Prototypes and
measurement programs live in `spikes/apollo-json-ownership-spike`; all
numbers below are from release builds on an Apple M3 Max and regenerate with
`cargo run --release --bin q2_pinning` (and `q3_merge`, `q4_lazy_leaves`)
inside that crate.

## Q2 — refcount granularity: whole-arena, not chunk-level

**Decision: whole-arena refcounting. `detach()` is the pinning mitigation;
chunk-level counting does not earn its bookkeeping.**

Method: simulate the arena layout of real fixture documents (under
DFS-completion bump allocation a subtree occupies one contiguous node-arena
range plus one contiguous input range), retain ~1% of each document as
entity-sized subtrees spread across it, and compute pinned residency under
each granularity. Selected rows (bytes pinned, amplification vs retained):

| fixture | arena | whole-arena | 16K chunks | 64K chunks | 256K chunks |
|---|---|---|---|---|---|
| entity_heavy/1MB | 2.6 MB | 2.6 MB (245x) | 1.3 MB (119x) | 2.6 MB (237x) | 2.6 MB (243x) |
| entity_heavy/10MB | 26.4 MB | 26.4 MB (270x) | 13.6 MB (139x) | 26.0 MB (266x) | 26.2 MB (268x) |
| list_heavy/10MB | 34.3 MB | 34.3 MB (326x) | 6.4 MB (61x) | 22.9 MB (218x) | 34.1 MB (324x) |
| number_heavy/10MB | 21.6 MB | 21.6 MB (205x) | 7.4 MB (71x) | 19.7 MB (187x) | 19.9 MB (190x) |
| wide_object/10MB | 35.0 MB | 35.0 MB (319x) | 1.0 MB (9x) | 2.9 MB (26x) | 10.5 MB (96x) |

Amplification by granularity for the two contrasting cases — spread
retention (entity-heavy) barely improves at any chunk size; clustered
retention (wide-object) is the only shape finer counting helps:

```mermaid
xychart-beta
    title "Pinned amplification by refcount granularity, entity_heavy/10MB (x retained)"
    x-axis ["whole-arena", "16K chunks", "64K chunks", "256K chunks"]
    y-axis "amplification, x retained bytes" 0 --> 330
    bar [270, 139, 266, 268]
```

```mermaid
xychart-beta
    title "Pinned amplification by refcount granularity, wide_object/10MB (x retained)"
    x-axis ["whole-arena", "16K chunks", "64K chunks", "256K chunks"]
    y-axis "amplification, x retained bytes" 0 --> 330
    bar [319, 9, 26, 96]
```

Reading:

- When retention is *spread* across the document — the realistic shape of
  "a plugin kept a few fields per entity" — chunks must be very small (16 KB)
  to cut pinning meaningfully, and even then half the arena stays resident on
  entity-heavy documents. At 64 KB chunks the reduction mostly disappears.
- Chunk-level counting only shines when retention is *clustered* (the
  wide_object row: one 5 KB object pins 9–96x instead of 319x).
- Amplification remains 60–350x under every granularity — two orders of
  magnitude. No granularity makes retention safe; only `detach()` does, and
  it is already a required API. Once retention paths must call `detach()`
  anyway, the residual benefit of finer counting is small.
- Cost side: chunk-level counting means a subtree share touches one atomic
  per chunk spanned (2 per retained subtree at 64 KB in the simulation, more
  for larger subtrees), and the allocator must track per-chunk counts —
  bookkeeping on the hot parse/share path to optimize the anti-pattern path.

## Q3 — mutation API: builder/sealed split, not `make_mut` alone

**Decision: a mutable builder document sealed into an immutable, shareable
document. In-place-when-unique remains the engine underneath; the builder
makes the fast path a type-level guarantee.**

Method: a minimal COW document (flat key-value objects, per-node sharing)
exposing both API shapes, merging the 8-chunk execution-merge sets. The
degraded case clones the in-progress document before each merge — the
"deferred telemetry / plugin snapshot" misuse a `make_mut`-only API cannot
prevent. Median times and copy-on-write clones per full merge:

| workload | builder+seal | make_mut (unique) | make_mut (clone retained) |
|---|---|---|---|
| overlapping_entities/100KB | 324 µs / 162 copies | 290 µs / 162 copies | 723 µs / 1142 copies |
| overlapping_entities/1MB | 1.65 ms / 1640 copies | 1.62 ms / 1640 copies | 4.74 ms / 11488 copies |
| disjoint_siblings/1MB | 0.5 µs / 1 copy | 0.5 µs / 1 copy | 2.6 µs / 15 copies |
| repeated_subtree/1MB | 3.6 µs / 18 copies | 3.5 µs / 18 copies | 11.8 µs / 134 copies |

```mermaid
xychart-beta
    title "8-chunk merge by mutation API, overlapping_entities/1MB (ms, lower is better)"
    x-axis ["builder+seal", "make_mut (unique)", "make_mut (clone retained)"]
    y-axis "median ms" 0 --> 5
    bar [1.65, 1.62, 4.74]
```

Reading:

- The builder costs nothing: it is the same code path as `make_mut` on a
  uniquely-owned document (identical times within noise). The remaining
  copies in the unique case are the required R4 path copies of nodes adopted
  from earlier chunks — present under either API.
- The degraded case is ~3x slower with ~7x the clones, and it is *silent*:
  nothing in a `make_mut`-only API tells the caller the merge stopped being
  in-place. On the router's per-request hot path that is a production
  regression waiting for an accidental `clone()`.
- The builder also answers the wasm mutation-API question (Q5 input): guests
  get a builder resource whose mutations are in-place by construction and
  which `seal()`s into a shareable handle — mutating methods on shared
  handles (returning new handles per mutation) would hand every guest the
  degraded path by default.

## Q4 — lazy leaf parsing: yes for numbers and string unescape

**Decision: store leaf scalars as raw spans; parse numbers and unescape
strings on access.**

Method: sonic-rs eager parse vs `use_rawnumber()` (numbers kept as input
spans, emitted verbatim), pass-through and sparse access:

| B1 pass-through | eager | lazy |
|---|---|---|
| number_heavy/100KB | 654 µs | 297 µs |
| number_heavy/1MB | 4.44 ms | 1.87 ms |
| entity_heavy/1MB | 1.68 ms | 1.57 ms |
| string_escape_free/1MB | 220 µs | 209 µs |
| string_escape_dense/1MB | 2.24 ms | 2.27 ms |

```mermaid
xychart-beta
    title "Lazy-leaf speedup over eager, B1 pass-through (x, higher is better; from the table)"
    x-axis ["number/100KB", "number/1MB", "entity/1MB", "escape_free/1MB", "escape_dense/1MB"]
    y-axis "eager time / lazy time" 0 --> 2.5
    bar [2.20, 2.37, 1.07, 1.05, 0.99]
```

| B3 sparse access (number_heavy/1MB) | eager | lazy |
|---|---|---|
| parse + access 0% of numbers | 1.98 ms | 1.57 ms |
| parse + access 1% | 1.98 ms | 1.60 ms |
| parse + access 10% | 2.03 ms | 1.82 ms |
| parse + access 100% | 2.17 ms | 3.50 ms |

The crossover, as the lazy/eager time ratio per access rate (below 1.0 the
lazy representation wins; computed from the table):

```mermaid
xychart-beta
    title "Sparse access, number_heavy/1MB: lazy time / eager time by access rate"
    x-axis ["0%", "1%", "10%", "100%"]
    y-axis "lazy / eager (below 1.0 = lazy wins)" 0 --> 2
    bar [0.79, 0.81, 0.90, 1.61]
```

Reading:

- Pass-through: lazy numbers are 2.2–2.4x faster end-to-end on number-heavy
  documents and never lose elsewhere. This is the zero-copy claim showing up
  before the crate even exists.
- Sparse access: lazy wins for every access rate up to ~10% and only loses
  when *every* number is read (crossover between 10% and 100%). Router
  traffic — pass-through with a handful of plugin reads — sits far below the
  crossover.
- Repeated access to the same leaf re-pays the parse each time under a pure
  span representation; if profiling ever shows a hot leaf read repeatedly,
  memoizing the parsed value in the node is a local optimization, not a
  design change.
