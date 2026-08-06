# apollo-json parser foundation: evaluation and recommendation

Status: spike outcome for Q1 of [apollo-json-requirements.md](./apollo-json-requirements.md).

**Recommendation: fork sonic-rs (0.5.8, Apache-2.0).** Keep its SIMD reader
and parser stages and its arena-backed document representation; replace its
owned-mutation node layer. simd-json is rejected as a document-model
foundation but its iterative parser is the reference for the depth-cap work.
A from-scratch parser is not justified: the sonic-rs evaluation did not fail.

Version basis: sonic-rs 0.5.8 and simd-json 0.17.3, read from the crates.io
sources. File references below are into those trees.

## Why sonic-rs's model is the target shape

sonic-rs's DOM is already the design's core model:

- A parsed document is an `Arc<Shared>` where `Shared { json: Vec<u8>, alloc:
  bumpalo::Bump }` — the arena owns the (padded copy of the) input bytes and
  bump-allocates all nodes (`src/value/shared.rs`).
- A `Value` is 16 bytes: a tagged `Meta` word plus a `Data` word. Document
  nodes (`str_node`, `rawnum_node`, `arr_node`, `obj_node`) hold raw
  pointers/spans into the arena; a `root_node` packs the `*const Shared`
  (recovered from the `Arc`) next to a node pointer (`src/value/node.rs`).
- Cloning any node that lives in an arena produces a new root handle and bumps
  the arena's `Arc` strong count — one atomic, no deep copy, no per-node
  destructor traversal on drop.

The riskiest property — a subtree reference held across two documents with the
source arena kept alive — works on **stock** sonic-rs. The prototype at
`spikes/apollo-json-share-prototype` proves behaviorally (via a counting
global allocator) that:

- a subtree handle cloned out of document A and inserted into document B keeps
  A's arena alive after A is dropped, and the arena is freed when the last
  handle drops;
- the handle is `Send + Sync + 'static` and reads/serializes correctly on
  another thread — the shape the external-handle requirement (R7) needs;
- the same subtree referenced twice serializes twice (DAG expansion);
- with `use_rawnumber()`, an untouched document round-trips byte-identically,
  including non-canonical number forms like `1e2` and `1.50`.

## What must change in a fork

Concrete list, in order of invasiveness:

1. **Replace the owned-mutation node layer (R2, R4, R10).** Mutating a shared
   node converts it to "owned" nodes backed by `Arc<Vec<Value>>` and
   `Arc<AHashMap<FastStr, Value>>` (`src/value/node.rs`). That is exactly the
   per-node-refcount shape the requirements reject, and the hash map loses
   insertion order, breaking the byte-identical serialization bar for any
   mutated document. Replace with the design's flat key-value vectors
   allocated in an arena owned by the mutating document, path-copy COW for
   shared nodes, and in-place mutation when the arena is uniquely owned.
   This is the bulk of the fork and is new code rather than modified code.
2. **Make parse iterative with a configurable depth cap (R8).**
   `parse_array`/`parse_object`/`dispatch_value` are mutually recursive with
   no depth check (`src/parser.rs`); nesting depth is bounded only by the
   physical stack. The prototype demonstrates a stack-overflow abort at depth
   500 on a default 2 MiB test thread in a debug build. simd-json's stage 2
   (`src/stage2.rs`) is the reference: a flat loop over structural indexes
   with an explicit `Vec<StackState>` stack. Serialize/equality/conversion in
   the new node layer must be iterative from the start.
3. **Impose the arena size cap and a bounded growth policy (R1).** `Shared`
   is created with `Bump::default()` and no limit; bumpalo doubles its chunk
   size on exhaustion, and the DOM parse pre-allocates a temporary node
   buffer sized for the worst case — `json_len / 2 + 2` nodes of 16 bytes,
   i.e. **8x the input** (`src/value/node.rs`, `DocumentVisitor::new`),
   heap-allocated fresh per parse once the input exceeds the ~400 KB
   thread-local reuse threshold (`src/value/tls_buffer.rs`). Measured: peak
   heap sits ~9x above resident for every document from 1 MB up (see the
   benchmark crate's `MEMORY.md`); parse of a 100 MB document would
   transiently allocate ~800 MB of scratch alone. The fork must replace both
   with fixed-size chunk growth (nodes spill into a new chunk instead of a
   bigger one; the temporary structure grows incrementally) and wire a
   configurable cap — counting the padded input copy `Shared.json` holds —
   that turns limit-exceeded into a hard parse error.
4. **Default leaf storage to raw spans (R6, R10).** Numbers already stay as
   raw spans under `use_rawnumber()`; make that the only mode. Strings parse
   zero-copy today when unescaped, but escape-bearing strings are unescaped at
   parse and re-escaped at serialize, so pass-through output is
   byte-identical only for escape-free strings. The fork must retain the
   original escaped span alongside (or instead of) the unescaped form and
   emit it verbatim; unescape lazily on access (the Q4 spike measures the
   trade-off).
5. **Refcount granularity hook (Q2).** Refcounting is whole-arena
   (`Arc<Shared>`); bumpalo's chunks are internal and uncounted. Chunk-level
   counting means replacing `Bump` with a chunked allocator owned by the
   fork. Build the whole-arena version first; the ownership-model spike
   measures whether chunk-level pays for itself before that surgery is
   committed to.

Unchanged and reused: the SIMD reader/skip layer (`src/reader.rs`,
`src/util/`), string/number parsing, the `Shared` arena representation, the
root-handle packing, and SIMD-accelerated serialization.

## Why extension (not a fork) does not work

Changes 1 and 4 alter observable semantics — mutation representation, key
ordering, number and string round-trip — none of which can ship behind an
upstream feature flag without effectively maintaining two document models in
one crate. sonic-rs also exposes the pieces we would need to build on top
(`Shared`, `Meta`, the visitor) as `doc(hidden)` or crate-private, so an
out-of-tree extension would depend on internals with no stability story.
Narrow patches that are upstream-able and reduce fork drift: the depth cap
and the allocation limit (2 and 3). Submit those upstream regardless.

## Why not simd-json

simd-json 0.17.3 (Apache-2.0 OR MIT) has the better parse architecture —
stage 2 is already iterative with an explicit stack — but the wrong document
model for this design:

- **The tape borrows the input.** `Tape<'input>` is `Vec<Node<'input>>` with
  string nodes as `&'input str` (`src/value/tape.rs`). Ownership, sharing,
  and `'static` handles would require wrapping input + tape in a new
  refcounted owner — new machinery, not an extension of existing machinery.
- **Parsing mutates the input buffer.** Strings are unescaped in place over
  the input bytes, destroying the original spans that verbatim pass-through
  serialization needs. This is load-bearing in its API (`from_slice` takes
  `&mut [u8]`) and cannot be turned off.
- **No usable mutation path.** The tape is read-only; mutation goes through
  the separate owned DOM (`src/value/owned.rs`), a per-node boxed tree
  equivalent to `serde_json::Value` — adopting it forfeits the arena design
  entirely.
- Object field access on the tape is a linear scan; fine for the router's
  iterate-heavy pattern, but every random access pays it.

Building sharing + COW + verbatim serialization on simd-json means writing
the entire document model from scratch on top of only its two parse stages,
while also fighting the in-place unescape. The sonic-rs fork starts from a
working arena/handle model and replaces less.

## Fork posture

- License: Apache-2.0, fork-friendly; keep attribution and license headers.
- Upstream (github.com/cloudwego/sonic-rs) is active; drift risk concentrates
  in the parser/SIMD layer we keep — track upstream fixes there, ignore the
  DOM layer we replace.
- The fork lives as an internal crate (vendored source, not a git dependency)
  so the replaced node layer, the workspace toolchain, and the correctness
  gates (fuzzing, Miri/ASan, loom) apply to it like any other platform code.
