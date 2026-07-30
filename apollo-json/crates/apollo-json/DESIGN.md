# apollo-json — design

How the crate hangs together, written for an engineer joining the project.
It describes the implementation as it stands; the *why* behind the
requirements (workload analysis, measured decision records) lives in
[`docs/apollo-json-requirements.md`](../../../docs/apollo-json-requirements.md)
and the linked decision documents. Recorded performance and memory numbers
are in the benchmark crate's
[`RESULTS.md`](../apollo-json-benchmarks/RESULTS.md) and
[`MEMORY.md`](../apollo-json-benchmarks/MEMORY.md).

## The mental model in one paragraph

A parsed `Document` is an **arena**: the input bytes plus flat tables of
plain-data nodes, all behind a single `Arc`. Leaf values are byte spans into
the input, decoded lazily on access. Subtrees can be **shared across
documents by reference** — a share is one atomic increment, never a copy.
Mutation goes through a **builder**: it edits in place when it owns the
arena, and copies only the nodes along the mutated path when it does not.
Serializing an untouched document writes the original input spans back out
verbatim. The lifecycle is always:

```
parse ──▶ Document (immutable, shareable)
              │  read / share handles
              ▼
            edit() ──▶ DocumentBuilder (mutable, uniquely owned)
                            │  set / remove / push / merge / cursors
                            ▼
                          seal() ──▶ Document ──▶ serialize
```

## The arena

`arena::Arena` owns everything a document refers to:

```mermaid
flowchart LR
    subgraph Arena
        input["input: Bytes\n(the original JSON)"]
        nodes["node chunks\nVec&lt;Vec&lt;Node&gt;&gt;\n4096 nodes × 12 B = 48 KiB/chunk"]
        children["child slabs\nSlabs&lt;Child&gt;\n64 KiB chunks"]
        entries["entry slabs\nSlabs&lt;Entry&gt;\n64 KiB chunks"]
        text["owned-text slab\nSlabs&lt;u8&gt;\n64 KiB chunks"]
        foreign["foreign table\nVec&lt;ForeignRef&gt;"]
    end
    nodes -- "Span {start, len}" --> input
    nodes -- "SlabRef" --> children
    nodes -- "SlabRef" --> entries
    nodes -- "SlabRef" --> text
    children -- "Child (foreign bit set)" --> foreign
    foreign -- "Arc&lt;Arena&gt; + NodeId" --> other["another document's Arena"]
```

- **`input`** — the document bytes, held as `Bytes` so streaming
  serialization can yield zero-copy slices of it.
- **Node chunks** — nodes are addressed by `NodeId` (a `u32` index);
  `chunks[id / 4096][id % 4096]`. The first chunk is sized from
  `input_len / 16` and ramps up; after that, growth is one fixed 48 KiB
  chunk at a time.
- **Slab stores** (`slab::Slabs<T>`) — append-only chunked storage for
  container children, object entries, and owned text. A `SlabRef` is
  `(chunk: u16, start: u16, len: u32)`. Runs larger than a chunk get a
  dedicated chunk sized exactly to the run.
- **Foreign table** — references to nodes owned by *other* arenas; each
  entry holds an `Arc<Arena>` and a `NodeId` (see sharing, below).

**Growth policy: fixed-size chunks, no geometric doubling, no worst-case
pre-allocation.** Peak heap during parse tracks what the document actually
retains, within roughly one chunk of slack. The arena maintains a running
byte count (`Arena::bytes()`), and the parser aborts with
`JsonError::ArenaLimitExceeded` when input + nodes + slabs would exceed
`ParseOptions::max_arena_bytes` (default 256 MiB, additionally clamped to
`u32::MAX` because spans and ids are `u32`).

## Node representation

Nodes are plain `Copy` data — nothing in a node owns heap memory, which is
what makes drop O(chunks) rather than O(nodes):

| type | size | contents |
|---|---|---|
| `Node` | 12 B | tag + `Span` / `SlabRef` / overlay index |
| `Child` | 4 B | `u32`; high bit picks local `NodeId` vs foreign-table index |
| `Entry` | 16 B | `KeyRef` (span or owned text) + `Child` |

The `Node` variants: `Null`, `Bool`, `Number(Span)` /
`OwnedNumber(SlabRef)`, `String { span, escaped }` / `OwnedString(SlabRef)`,
`Array(SlabRef)`, `Object(SlabRef)`, and the builder-only `MutArray(u32)` /
`MutObject(u32)` overlays (never present in a sealed document). `Owned*`
variants hold values introduced by mutation or conversion in the arena's
owned-text slab; everything parsed stays a span into the input.

Memory layout of `{"a":1,"tags":["x","y"]}` after parse:

```mermaid
flowchart TB
    subgraph input["input bytes"]
        direction LR
        b["{&quot;a&quot;:1,&quot;tags&quot;:[&quot;x&quot;,&quot;y&quot;]}"]
    end
    subgraph nodes["node chunk"]
        n0["0: Number span(5,1) → 1"]
        n1["1: String span(16,1) → x"]
        n2["2: String span(20,1) → y"]
        n3["3: Array → child slab [1,2]"]
        n4["4: Object → entry slab"]
    end
    subgraph entryslab["entry slab"]
        e0["key span(2,1)=a, child 0"]
        e1["key span(8,4)=tags, child 3"]
    end
    subgraph childslab["child slab"]
        c0["Child(1)"]
        c1["Child(2)"]
    end
    n4 --> entryslab
    n3 --> childslab
```

Containers finish parsing *after* their children, so a container's children
always occupy one contiguous slab run — iteration is a linear scan over a
dense slice, and object lookup is a linear key compare that short-circuits
on length (key lengths live in the `KeyRef` itself).

## Ownership and refcounting

The unit of ownership is the **whole arena**: `Arc<Arena>`, one atomic
refcount. Both public owner types are just `(Arc<Arena>, NodeId)` pairs:

- `Document` — points at the root node.
- `NodeHandle` — points at any node; `Send + Sync + 'static`, outlives the
  `Document` it came from.

Cloning either is one atomic increment. There are **no per-node refcounts
and no per-node destructors**: dropping the last reference to an arena frees
its chunks wholesale. The only non-trivial drop work is releasing the
foreign table — `Arena::drop` unwinds chains of cross-arena references
iteratively (draining doomed arenas' tables into a work list) so a 50k-deep
chain of compositions cannot recurse through nested drops.

A three-document composition looks like this:

```mermaid
flowchart LR
    HC["Document C"] --> AC
    HA["Document A"] --> AA
    HB["Document B"] --> AB
    subgraph AC["Arena C (composition)"]
        FT["foreign table"]
    end
    FT -- "Arc" --> AA["Arena A"]
    FT -- "Arc" --> AB["Arena B"]
```

Dropping `Document A` and `Document B` leaves both arenas alive — arena C's
foreign table pins them. Dropping `Document C` then releases all three.

**Why cycles are structurally impossible.** An arena's foreign table only
grows while a `DocumentBuilder` owns the arena *mutably*, and builders can
only adopt subtrees of **sealed** documents. For arena X to gain a reference
to arena Y, Y must already exist behind an `Arc`. Could Y in turn reference
X? Only if X was behind an `Arc` when Y was built — but then
`Arc::try_unwrap` would have failed for X and the builder would be editing a
*copy*, not X itself. Seal-before-share plus unique-or-copy mutation means
the reference graph is always a DAG ordered by seal time, so plain `Arc`
counting cannot leak.

## Cross-document sharing

A container child is a `Child`: either a local `NodeId` or (high bit set) an
index into the foreign table, whose entry holds `Arc<Arena>` + `NodeId` of
the owning arena. Traversal resolves transparently (`arena::resolve` for
borrowed reads, `resolve_owner` when an owned handle is needed), so readers
never notice arena boundaries.

Sharing has **DAG semantics**: the same `NodeHandle` adopted twice produces
two references to one subtree, and serialization expands it at every
reference — the serialized form can be much larger than the resident form.
Nothing is ever copied at share time.

The flip side: **sharing pins whole arenas**. A handle to one 60-byte entity
keeps the entire source arena resident (see [Retention](#retention)).

## Mutation

Mutation goes through `DocumentBuilder` — the builder/sealed split makes
"in place when unique" a type-level guarantee instead of a runtime hope.

- `DocumentBuilder::new()` starts from an empty object.
- `Document::edit()` / `DocumentBuilder::from_document(doc)` consumes the
  document. If it holds the **last** reference (`Arc::try_unwrap`
  succeeds), the builder takes the arena over and mutates it in place. If
  the arena is shared, the builder starts a fresh arena whose root is a
  foreign reference to the old one, and mutations **path-copy**.

**Path copying** (`localize_child`) is shallow, one level at a time: copying
a foreign container imports its own structure into the builder's arena while
every child becomes a foreign reference back into the source. Only the nodes
*along the mutated path* are ever copied; untouched siblings stay shared.
No holder of the original document can observe a builder's edits, in either
direction.

```mermaid
flowchart TD
    S["set(segment, value) at node N"] --> Q{"is N local\nto the builder's arena?"}
    Q -- "yes (unique take-over,\nor already localized)" --> IP["write in place:\nreplace slab slot, or append\nvia mutable overlay"]
    Q -- "no (foreign child)" --> PC["localize: shallow-copy N into\nbuilder arena; children become\nforeign refs to source"] --> IP
```

**Overlays.** Container slabs are written once, so replacing a child is an
in-place slab write, but *growth* (new key, append) opens the container into
a mutable overlay (`Node::MutArray` / `MutObject` pointing into the
builder's overlay vectors). `seal()` flattens every overlay back into packed
slabs — a sealed document is always in the immutable form.

**Cursors** (`ValueMut`, from `builder.get_mut(...)`) navigate the
copy-on-write spine **once**; every subsequent edit at the cursor is a local
operation with no re-descent from the root. Cursors chain by value and carry
the single `&mut` borrow of the builder, so a cursor cannot outlive the
builder or race other edits. The path-based methods (`set_path`,
`remove_path`, `push_path`) exist for computed paths; `set`/`remove`/`push`
plus cursors are the primary API.

**Merge** (`builder.merge(&other)`) is the execution-merge workload: object
keys union recursively, array elements merge index-wise (extras appended),
scalars and mismatched shapes replace. Subtrees taken from `other` are
adopted **by reference**. The fold runs with an explicit stack; descending
localizes the target spine exactly like any other mutation.

## Serialization

The serializer's contract: **untouched input spans are emitted verbatim**.
Numbers keep their exact literal (`1e2`, `1.50`), strings keep their
original escape spelling (`A` stays `A`), key order is insertion
order — an unmodified document round-trips byte-identically. Values
introduced by mutation live as owned text and are escaped with
`serde_json`-compatible rules on the way out. All walks are iterative.

Four forms, all producing identical bytes:

- `to_vec()` / `to_string()` / `to_bytes()` — one buffer, sized from the
  arena's input length.
- `write_to(writer)` — chunked writes (16 KiB) without one contiguous
  buffer.
- `into_chunks(target_size)` — an owned `Iterator<Item = Bytes>` suitable as
  an HTTP response body. Output accumulates in a small buffer that flushes
  near the target size, **except** that input spans of at least
  `max(target/2, 64)` bytes are yielded as zero-copy `Bytes` slices sharing
  the arena's input buffer (shorter spans are cheaper to copy than to
  refcount). A held chunk can therefore pin a source arena's input buffer.

**Lazy leaves.** Parsing records spans; decoding happens on access:
`as_f64`/`as_i64`/`as_u64` parse the literal, `as_str` unescapes only if the
span contains an escape (escape-free strings borrow the input). Router
traffic reads a handful of fields per document, so pass-through never pays
for decoding it doesn't use.

## Parsing

`parse::parse` is a single pass with an explicit frame stack — never
recursive, so nesting depth is bounded by `ParseOptions::max_depth`
(default 128), not the thread stack.

- **Scratch stacks.** Children of every open array and entries of every open
  object accumulate in two reusable scratch vectors, contiguous per frame;
  when a container closes, its tail range is copied into an arena slab and
  the scratch truncates. No per-container heap allocation.
- **UTF-8 is validated once** for the whole input up front (`simdutf8`);
  string spans never need re-validation because quotes are ASCII and cannot
  split a multi-byte character.
- **String scanning is the hot loop** and the only `unsafe` in the crate
  (`simd.rs`): on aarch64 a NEON classifier finds the first quote, escape,
  or control byte 16–64 bytes at a time; everywhere else (and under Miri) a
  portable `memchr`-based scanner is used. Whitespace and digit runs skip
  word-at-a-time (SWAR).
- **Duplicate keys** collapse with `serde_json` `preserve_order` semantics:
  first position, first spelling, last value. Narrow objects use a linear
  scan; an object growing past 32 members switches to an `ahash` index.
- **Limits are hard parse errors**, not degradation: depth →
  `DepthLimitExceeded`, arena size (checked as nodes are pushed) →
  `ArenaLimitExceeded`, malformed input → `Syntax { offset, reason }`.
- **Recycling.** A parse-and-drop loop can reuse storage: `ParseBuffers`
  carries a cleared arena (chunk capacity kept, oversized dedicated slab
  chunks dropped) plus the parser's scratch vectors between
  `Document::parse_with_buffers` calls, and `Document::recycle` reclaims a
  document's arena into it — only when it holds the last reference, so
  shared documents are simply dropped. Steady state allocates roughly the
  document's `Arc` and the parser stack. Caps apply unchanged: recycled
  storage that would exceed the arena cap is discarded, never an error.

## Retention

Pinning is by design: a `NodeHandle` (or a composition) keeps every arena it
references fully resident, which is the right trade *within* a request and
for caches that own their arenas anyway. It is the wrong trade for anything
that outlives its source — retaining 1% of a document pins 100% of it.

The retention boundary:

- `Document::is_self_contained()` — does this document pin any other
  document's arena?
- `Document::into_self_contained()` — identity (and allocation-free) when
  already self-contained; otherwise a deep copy into a fresh minimal arena.
  Anything storing documents beyond the request lifecycle — caches,
  subscription state, deduplication — must call this or require
  self-contained inputs.
- `NodeHandle::detach()` — the same severing for a single fragment.
- `Document::compact()` — unconditional deep copy (prefer
  `into_self_contained`).

Detach/compact copy spans verbatim into the new arena's input buffer, so the
result still serializes byte-identically.

## Conversion to the legacy type

`to_legacy()` / `from_legacy()` convert to and from
`serde_json_bytes::Value` in a single iterative walk with no intermediate
byte buffer. Numbers cross via their literal text and take on `serde_json`'s
reading (integers as `i64`/`u64`, everything else `f64`; out-of-range
literals saturate) — the legacy type simply cannot represent more. This
boundary is meant to be paid only where a legacy consumer is actually
registered.

## Where things live

The crate is small; each module is one concern. `lib.rs` wires up: arena and
slab storage, the node representation, the parser and its vectorized
scanner, the immutable read surface (`document`), the builder and cursors,
the serializers (buffered, streaming), detach/compact, legacy conversion,
text escaping, errors, and parse options. Tests are integration-style under
`tests/` (round-trip, sharing, mutation, cursor, limits, memory,
concurrency, and proptest-based sharing-algebra properties), with fuzz
targets under `fuzz/`.
