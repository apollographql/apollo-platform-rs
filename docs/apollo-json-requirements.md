# apollo-json — Requirements & Design Notes

Status: ACTIVE — spike questions resolved and decisions recorded inline; the
benchmark-gate decision is [GO](./apollo-json-go-no-go.md).

## Context

The Apollo Router's request pipeline is being reworked into a clean set of tower
layers and services with hook points aligned to OTel-style stages
(`http.server`, `json.server`, `graphql.server`, `graphql.execution`,
`graphql.client`, `json.client`, `http.client`). Two upcoming platform crates
underpin that work:

- **apollo-json** (this document): an arena-backed JSON document model with
  structural sharing, replacing `serde_json_bytes` on the router's hot path
  (subgraph response parse → execution merge → client response serialization).
- **apollo-wasm** (separate doc, TBD): a wasmtime/WASI extensibility host whose
  WIT interface exposes JSON documents to guests **by handle** into host
  memory — no full-document serialization across the wasm boundary.

The router will convert to the legacy `serde_json_bytes` representation
**lazily**, only at boundaries where a legacy extension (native `Plugin`,
rhai) is actually configured. Coprocessors and wasm extensions serialize to
bytes at the boundary anyway and never need the legacy in-memory type.

The wasm handle model and this crate are co-designed: a guest-held handle is an
external reference that must keep the referenced subtree (and therefore its
arena) alive. The ownership model here is a hard dependency of the wasm ABI.

## Core model

A **document** is a tree of nodes allocated in one or more **arenas**. Nodes
are immutable once shared. Documents provide copy-on-write mutation with
structural sharing across documents.

### R1. Arena-backed parsing

- Parse from bytes into a bump-style arena allocated in **chunks**.
- A configurable **maximum arena size** per parse; exceeding it is a hard
  parse abort (DoS posture, consistent with the router's body-limit handling).
- **Bounded growth policy: fixed-size chunks, no geometric doubling, no
  worst-case pre-allocation.** Peak heap during parse must track document
  need with a small constant. Measured motivation: sonic-rs pre-allocates a
  temporary node buffer of 8x the input size per parse (and its bumpalo
  arena doubles chunk sizes), so parsing a 10 MB document transiently
  allocates ~13x the input — ~9x above what the parsed document actually
  retains. See the benchmark crate's `MEMORY.md`.
- **Hardware-accelerated** (SIMD) parsing. Do not hand-roll the SIMD layer:
  the spike must first evaluate extending or forking `sonic-rs` (whose
  arena/tape document model is closest to this design) and `simd-json` before
  any from-scratch parser is considered.
- The arena owns (or holds) the input bytes so leaf values can be stored as
  **raw byte spans** into the input (see R6).

### R2. Reference counting at arena/chunk granularity — NOT per node

- A node reference = (pointer/index, refcount on the owning arena or chunk).
- Sharing a subtree bumps one atomic counter; dropping the last reference
  frees whole chunks with **no per-node destructor traversal**.
- Per-node refcounts are explicitly rejected: they reintroduce scattered
  atomics, drop traversal, and per-node overhead — at that point the arena is
  just a fancy allocator and the design has no advantage over
  `serde_json_bytes`.

**Accepted consequence — memory amplification via pinning.** A retained
16-byte fragment pins the arena/chunk it was parsed into (same failure mode as
slicing a large buffer with `bytes::Bytes`). Request-scoped lifecycles are
fine; long-lived retention (response caches, subscriptions, dedup) is not.

- Mitigation (required API): `detach()` / `compact()` — deep-copy a subtree
  into a fresh minimal arena, severing the pin. First-class, documented as
  mandatory for any retention beyond the request lifecycle.
- Chunk-level (vs whole-arena) counting reduces amplification granularity;
  whether it pays for its bookkeeping is a spike question (Q2).

### R3. Structural sharing across documents

- Copying a subtree from one document into another stores a **reference** to
  the original subtree, never a deep copy. The source arena stays alive via R2.
- Documents are therefore **DAGs**, not trees: the same subtree may be
  referenced multiple times; serialization expands every reference.
  - Consequence: serialized size can exceed in-memory size. Any size
    accounting for limits/demand-control must count **serialized expansion**,
    not arena bytes.
  - Cycles are structurally impossible (references only to existing immutable
    subtrees).

### R4. Copy-on-write mutation with path copying

- Mutating a node that is **shared** clones the path from the mutated node up
  to the mutating document's root; siblings off the path keep referencing the
  original nodes. New nodes go into an arena owned by the mutating document.
- Mutating a node the document **uniquely owns** (refcount 1) mutates
  **in place** — the `Arc::make_mut` pattern. This is REQUIRED, not an
  optimization: the router's execution merge repeatedly mutates overlapping
  paths while assembling a response, and naive path copying would re-clone the
  same spine per merge, making it slower than today's deep-clone code.
  - With in-place-when-unique, the merge degenerates to cheap in-place
    mutation of the (uniquely owned) response tree holding references into
    the shared, immutable subgraph-response arenas — the intended behavior.
  - Consider making the cheap path a type-level guarantee: a mutable
    **builder** document (uniquely owned during assembly) that is `seal()`ed
    into an immutable, shareable document. Spike question Q3.

### R5. Mutation isolation

- A node reachable from more than one owner is immutable. If document B
  mutates inside a subtree shared with document A, B path-copies up to B's
  root; A never observes B's changes. This falls out of R4 — it is an
  invariant to enforce (debug assertions), not separate machinery.
- The same invariant is what makes node handles `Send + Sync`.

### R6. Zero-copy pass-through serialization

- Leaf scalars (strings, numbers) are stored as raw byte spans into the
  original input; numbers parse lazily on access; strings unescape lazily
  where profitable.
- The serializer emits **untouched spans verbatim**. A GraphQL router passes
  most subgraph bytes through unmodified — for typical traffic this is
  expected to be the single largest win in the design, larger than the
  sharing machinery. Serialization should also be SIMD-accelerated
  (sonic-rs provides this).

### R7. Node/handle properties

- Node handles: `Send + Sync + 'static` (tower bounds, tokio worker
  migration, wasm handle tables). Atomic refcounts at chunk granularity keep
  contention negligible.
- **External handle support** for the wasm host: stable owned handles that pin
  a subtree, created/dropped from outside the crate. WIT resource lifetimes
  map 1:1 onto these (guest drops handle → decrement; instance drop runs
  destructors → leak bound is the request scope).

### R8. No recursion, bounded depth

- No recursion in parse, drop, serialize, equality, or conversion — iterative
  with explicit stacks throughout. Configurable maximum nesting depth.
- Deeply nested adversarial documents are a standard router attack; a stack
  overflow in any of these paths is a P0.

### R9. Serde and legacy interop

- `serde::Serialize` / `Deserialize` implementations.
- An **optimized single-walk converter** to/from `serde_json_bytes::Value`.
  The router's lazy-conversion compatibility story (legacy plugins/rhai see
  old types only when configured, per-stage) depends on this being cheap.

### R10. Behavioral compatibility with `serde_json_bytes`

Observable behavior must match on: duplicate-key handling, number
precision/format round-trip, key ordering on serialize, UTF-8 handling.
**Bar: byte-identical serialized output for untouched documents** — otherwise
response diffing and telemetry light up during the router migration.

## Data-structure decision

Object nodes are **flat key-value vectors**, not persistent maps
(HAMT/B-tree):

- Router workloads are parse-heavy, iterate-heavy, serialize-heavy,
  mutate-light. Flat vectors win on all three hot dimensions.
- Cost accepted: path-copying a wide object (e.g. 500 keys) to change one key
  is O(width). See anti-goals.

## Anti-goals

- **Repeated COW mutation of very wide objects** is not a supported hot path.
  (Unique-ownership in-place mutation covers the execution merge; anything
  else doing hot-loop mutation of shared wide objects is misusing the crate.)
- **Long-lived retention without `detach()`** — pinning is by design;
  retention paths must compact.
- General-purpose mutable JSON DOM ergonomics. This crate optimizes a
  pipeline: parse → share → merge (unique) → serialize.
- Owning a from-scratch SIMD parser unless the sonic-rs/simd-json evaluation
  fails (Q1).

## Spike questions (resolve before any router integration)

- **Q1 — DECIDED: fork sonic-rs.** Cross-document sharing and external
  handles work on stock sonic-rs; the fork replaces its owned-mutation
  layer, makes parse iterative with a depth cap, and adds the arena size
  cap. Evaluation and the concrete change list:
  [apollo-json-q1-parser-foundation.md](./apollo-json-q1-parser-foundation.md).
- **Q2 — DECIDED: whole-arena refcounting.** Under realistically spread
  retention, chunk-level counting cuts amplification meaningfully only at
  16 KB chunks and still leaves it at two orders of magnitude; `detach()`
  is the real mitigation and is already required. Measurements:
  [apollo-json-q2-q4-ownership-model.md](./apollo-json-q2-q4-ownership-model.md).
- **Q3 — DECIDED: builder/sealed split.** The builder costs nothing over
  `make_mut` on a uniquely-owned document and removes the silent ~3x
  degraded mode a retained clone causes mid-merge. Same doc as Q2.
- **Q4 — DECIDED: lazy leaves.** Raw-span numbers make number-heavy
  pass-through 2.2–2.4x faster and win sparse access below a ~10%-of-leaves
  access rate; router traffic sits far below the crossover. Same doc as Q2.
- **Q5 — DECIDED: builder resource.** Mutating WIT methods returning new
  handles would hand guests the measured ~3x degraded copy-on-write path by
  default; a builder resource makes in-place mutation structural. Handed to
  the apollo-wasm WIT design:
  [apollo-json-q5-wasm-mutation-api.md](./apollo-json-q5-wasm-mutation-api.md).

## Benchmark gate (go/no-go before router changes)

Workload-shaped, not micro. Every benchmark below runs across the full
fixture matrix — a single "representative" payload is not sufficient
evidence, because the zero-copy and sharing wins are expected to vary
dramatically with document size and shape.

**Fixture matrix (size × shape):**

- Sizes: tiny (~1 KB), small (~10 KB), medium (~100 KB), large (~1 MB),
  extra-large (~10 MB, near the arena cap).
- Shapes: entity-heavy (many small objects, federation `_entities`
  responses), list-heavy (long arrays), deeply nested (at and near the depth
  cap), wide objects (hundreds of keys — the accepted O(width) COW cost),
  string-heavy (both escape-free and escape-dense), number-heavy
  (int/float/high-precision mix).
- Scenario variants where relevant: high sharing factor (same subtree
  referenced many times, serialized expansion ≫ arena size), mutation-heavy
  merge (B2 with overlapping paths), pass-through with zero mutation (B1
  best case) and with sparse mutation (B1 worst case for span invalidation).

Fixtures are captured from real federated subgraph traffic where possible
and synthesized for the extremes. The same corpus doubles as the
differential-testing corpus in the correctness gate below.

| # | Benchmark | What it validates |
|---|-----------|-------------------|
| B1 | Parse + serialize pass-through | R1, R6 — the zero-copy claim |
| B2 | Execution-style merge of N entity responses into one document | R3, R4 — sharing + in-place-when-unique |
| B3 | Sparse field access (plugin-style: read/modify a handful of fields) | COW cost model; feeds the wasm handle-vs-bulk crossover |
| B4 | Convert to/from `serde_json_bytes::Value` | R9 — the lazy-conversion boundary tax |
| B5 | Pinning/memory profile: retain 1% of parsed data, measure resident amplification with and without `detach()` | R2's accepted consequence |
| B6 | Parse memory profile: peak and resident heap vs input size across the matrix (counting allocator) | R1's bounded growth policy — no worst-case pre-allocation, no chunk doubling |

Baselines: `serde_json_bytes` (router today), raw `sonic-rs` and `simd-json`
(what the sharing machinery costs vs a plain fast parser).

Downstream (wasm spike, not this crate): B3's document drives handle-based
wasm access vs rhai interpreter vs coprocessor HTTP round-trip on identical
payloads — the numbers that justify the extensibility migration.

## Correctness & safety gate

Ships with the crate, same go/no-go weight as the benchmark gate. The crate
is arena-backed (unsafe code), manually refcounted, `Send + Sync`, and sits
on a DoS-exposed hot path — example-based unit tests alone are not adequate
evidence for any of those properties.

| # | Requirement | What it validates |
|---|-------------|-------------------|
| C1 | Parser fuzzing (cargo-fuzz, CI-integrated) over raw bytes; structure-aware fuzzing over the mutation/sharing API (random share/mutate/detach/drop sequences) | R1, R8 — DoS posture; arena safety under arbitrary operation orderings |
| C2 | Differential corpus vs `serde_json_bytes`: JSONTestSuite + captured subgraph responses parsed by both, serialized output diffed byte-for-byte | R10 — the byte-identical bar, verified rather than asserted |
| C3 | Property-based tests for the sharing algebra: A never observes B's mutations (R5), in both directions — source mutated after sharing, and a composition mutated while shared; compositions of N≥3 source documents (each source arena released independently as references drop); `serialize(share(x)) == serialize(x)`; `detach()` produces an equal document whose arena is independent of the source | R3, R4, R5 — path-copy edge cases that example tests will miss |
| C4 | Miri and ASan/LSan in CI over the full test suite | Arena spans, manual refcounts — UAF and silent leaks (no per-node destructors means leaks are invisible without tooling) |
| C5 | Concurrency model checking (loom or equivalent) of chunk refcount increment/decrement/drop races across threads | R2, R7 — the `Send + Sync` claim |
| C6 | Adversarial input suite: depth at/over the cap in parse, drop, serialize, equality, and conversion; arena-cap overflow; pathological escapes and numbers; invalid UTF-8; duplicate keys | R1, R6, R8, R10 — the requirements name these attacks; this is the corresponding test obligation |
| C7 | Handle-lifecycle tests: external handle keeps subtree alive; drop releases; leaked handle is bounded by request scope (instance-drop destructor path) | R7 — the wasm ABI safety story |
| C8 | Functional `detach()`/`compact()` tests: deep-copy fidelity and pin actually severed (source arena freed after detach), independent of the B5 perf numbers | R2's mitigation, verified functionally |

## Router integration assumptions (for context, decided elsewhere)

- Flag-day cutover of the router's internal spine (fetch → execution merge →
  response formatting) to this crate; internals are `pub(crate)`, so this
  rides normal releases, while public-type changes ride the next major.
- Legacy conversion is **per-stage, on-registration**: a deployment with no
  native plugins/rhai at a stage pays zero conversion at that stage.
- Coprocessor support is reimplemented natively (wire protocol serializes
  from this crate directly); rhai is deprecated on the wasm timeline and is
  the only long-tail consumer of R9's legacy converter.
