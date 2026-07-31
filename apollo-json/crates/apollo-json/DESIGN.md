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

**"Arena" here is not a bump-pointer allocator.** Nothing in the crate
bumps a pointer and nothing resembles `bumpalo`: the arena is a chunked,
index-addressed document store — plain `Vec`-backed fixed-size chunks
addressed by `u32` indices (`NodeId`, `SlabRef`, `ForeignId`), which is why
everything outside the string scanner is safe Rust, why the byte cap can be
accounted exactly, and why the whole thing can be cleared and recycled
(`ParseBuffers`). What it shares with a classic arena — and why the word
stays — is the lifetime model: everything a document references lives in
one region that is freed wholesale, with no per-node bookkeeping.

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

### Worked example

Parse `{"user":{"id":7,"tags":["a","b"]}}` and this is the entire resident
state — one arena, no pointers, every reference an index or a byte span.
The input ruler below is what every `Span{start,len}` points into; nodes are
pushed in completion order (leaves before their containers, the root last),
so the root is always the highest `NodeId`:

```
offset:  0         1         2         3
         0123456789012345678901234567890123
input:   {"user":{"id":7,"tags":["a","b"]}}
```

```mermaid
flowchart LR
    subgraph nodes["node chunk 0 (NodeId = index)"]
        n5["5: Object(SlabRef{chunk:0,start:2,len:1}) = root"]
        n4["4: Object(SlabRef{chunk:0,start:0,len:2})"]
        n3["3: Array(SlabRef{chunk:0,start:0,len:2})"]
        n2["2: String{span:Span{29,1}, escaped:false} = b"]
        n1["1: String{span:Span{25,1}, escaped:false} = a"]
        n0["0: Number(Span{14,1}) = 7"]
    end
    subgraph entries["entries slab, chunk 0"]
        e0["[0] Entry{key: Span{10,2} = id, child: local(0)}"]
        e1["[1] Entry{key: Span{17,4} = tags, child: local(3)}"]
        e2["[2] Entry{key: Span{2,4} = user, child: local(4)}"]
    end
    subgraph children["children slab, chunk 0"]
        c0["[0] Child::local(1)"]
        c1["[1] Child::local(2)"]
    end
    n5 --> e2
    n4 --> e0
    n4 --> e1
    n3 --> c0
    n3 --> c1
    e2 --> n4
    e1 --> n3
    e0 --> n0
    c0 --> n1
    c1 --> n2
```

The text slab and the foreign table are empty: nothing was mutated and
nothing is shared. Every scalar is a span into the input — `7` is decoded
only if someone calls `as_i64()`.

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
Teardown is a loop over foreign tables, never a recursive walk over nodes —
watch how the doomed arena's own references migrate into the work list
instead of dropping inside its destructor:

```mermaid
flowchart TD
    d0["last Document(C) drops: Arc strong count hits 0"]
    d0 --> d1["Arena::drop(C): pending = take(C.foreign)"]
    d1 --> d2{"pop ForeignRef{arena, ..} from pending"}
    d2 -- "Arc::try_unwrap succeeds (last reference)" --> d3["append that arena's foreign table to pending, then free its chunks wholesale"]
    d2 -- "still shared elsewhere" --> d4["just decrement the count"]
    d3 --> d2
    d4 --> d2
    d2 -- "pending empty" --> d5["done: no per-node work (Node is Copy), stack depth constant"]
```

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

After `builder.set("tags", a.root_handle().get("user").unwrap().get("tags").unwrap())`
on a fresh builder, the sealed composition B looks like this. Note what is
*in* B: one node, one entry whose key text B owns, one foreign-table entry —
and nothing of the array itself, which stayed in A:

```mermaid
flowchart LR
    subgraph B["Arena B — the composition (input empty)"]
        bn0["node 0: Object(SlabRef{0,0,1}) = root"]
        be0["entries[0]: Entry{key: Owned(text 0..4), child: Child::foreign(0)}"]
        btext["text slab: tags"]
        bf0["foreign[0]: ForeignRef{arena: Arc, node: 3}"]
    end
    subgraph A["Arena A — the parsed source (strong count now 2)"]
        an3["node 3: Array(SlabRef{0,0,2}) = the tags array"]
        ainput["input: ...tags:[a,b]..."]
    end
    bn0 --> be0
    be0 --> btext
    be0 -- "high bit set = foreign index 0" --> bf0
    bf0 -- "Arc&lt;Arena&gt;" --> A
    bf0 --> an3
    an3 --> ainput
```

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

The two lifecycles end at the same `seal()` but do very different work.
Shared document — every step that touches a shared node copies exactly that
node into the builder's arena, one level at a time:

```mermaid
sequenceDiagram
    participant U as caller
    participant B as DocumentBuilder
    participant N as builder Arena (fresh)
    participant S as source Arena (shared)
    U->>B: doc.edit()
    B->>S: Arc::try_unwrap
    S-->>B: fails - another reference is alive
    B->>N: root = push_foreign(source root)
    U->>B: get_mut("user")
    B->>N: localize root: shallow-copy the object into an overlay
    Note over N,S: the copy's children are foreign refs back into S - siblings stay shared
    B->>N: localize the "user" child the same way
    B-->>U: ValueMut at the local copy
    U->>B: set("id", 8)
    B->>N: write the member slot: a local OwnedNumber
    U->>B: seal()
    B->>N: flatten overlays into packed entry slabs
    B-->>U: Document - S never observed anything
```

Uniquely owned document — the builder steals the arena and the same calls
become in-place writes:

```mermaid
sequenceDiagram
    participant U as caller
    participant B as DocumentBuilder
    participant A as Arena (taken over)
    U->>B: doc.edit()
    B->>A: Arc::try_unwrap
    A-->>B: succeeds - the arena moves into the builder
    U->>B: get_mut("user")
    B-->>U: ValueMut - the node is already local, nothing is copied
    U->>B: set("id", 8)
    B->>A: overwrite the slab slot in place (an overlay only if the object grows)
    U->>B: seal()
    B-->>U: Document - same arena, one Arc::new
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
scalars and mismatched shapes replace. Containers taken from `other` are
adopted **by reference**; scalars a merge *inserts* (new keys, appended
elements) are **copied** into the local arena — a few bytes of text cost
less than a foreign-table entry plus its refcount traffic — while replaced
slots and escaped strings stay by reference (a later chunk may overwrite a
replaced slot again, and an escaped string's original spelling only
survives as a span into its source input). The fold runs with an explicit
stack; descending localizes the target spine exactly like any other
mutation.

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

## Walkthrough: a cache-composition request

The pieces above compose into the driving workload: pull fragments from a
long-lived cache of parsed documents, write a few fields, stream the
response, drop everything. Watch the two zero-copy moments — adoption (an
`Arc` bump instead of copying the fragment) and streaming (a `Bytes` slice
of the cache arena's input instead of copying a large span) — and the drop
order at the end:

```mermaid
sequenceDiagram
    participant R as request handler
    participant B as DocumentBuilder
    participant O as output Arena
    participant C as cache Arena(s)
    R->>B: DocumentBuilder::new()
    R->>B: set("f0", cached.root_handle().get(...))
    B->>O: push_foreign(fragment) - one Arc bump, zero copies
    R->>B: get_mut(...).set(...) for each field write
    B->>O: local writes (path copies only along written paths)
    R->>B: seal()
    B-->>R: output Document
    R->>R: output.into_chunks(16 KiB)
    loop walk the output
        alt untouched input span of at least max(target/2, 64) bytes
            R->>C: input_bytes().slice(span) - zero-copy Bytes chunk
        else small span or owned text
            R->>R: append to the accumulator, flush near the target size
        end
    end
    R->>R: drop(output)
    Note over O,C: the output arena's ForeignRefs decrement the cache arenas' counts - the cache's own Arcs keep them alive
```

A held chunk can outlive the response: a zero-copy chunk shares the cache
arena's input buffer, which is exactly the pinning trade the
[Retention](#retention) section is about.

## Parsing

`parse::parse` is a single pass with an explicit frame stack — never
recursive, so nesting depth is bounded by `ParseOptions::max_depth`
(default 128), not the thread stack. The shape of a parse, including where
each error class fires:

```mermaid
sequenceDiagram
    participant C as caller
    participant D as Document::parse
    participant P as Parser
    participant V as vector scanner
    participant A as Arena
    C->>D: parse(input, options)
    D->>D: input longer than the arena cap?
    Note over D: Err(ArenaLimitExceeded) before any work
    D->>D: simdutf8 whole-input validation
    Note over D: Err(Syntax) at the first invalid byte
    D->>P: parse_document()
    loop one value at a time
        P->>P: skip_ws (word-at-a-time), dispatch on the next byte
        alt opens a container
            P->>P: depth check, push Frame
            Note over P: Err(DepthLimitExceeded) past max_depth
        else string
            P->>V: scan_string_content (NEON, memchr elsewhere)
            V-->>P: first quote / escape / control offset
            P->>A: push_node(String{span, escaped})
        else number or literal
            P->>A: push_node(Number(span) / Bool / Null)
        end
        Note over P,A: every push re-checks arena bytes + input against the cap
        opt a container closes
            P->>A: alloc_children / alloc_entries from the scratch tail
            P->>A: push_node(Array/Object(SlabRef))
        end
    end
    P-->>D: root NodeId
    D->>A: set_input(Bytes::from(input))
    D-->>C: Document{Arc(Arena), root}
```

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
  document's arena into it. Steady state allocates roughly the document's
  `Arc` and the parser stack.

The recycling cycle, including both refusal paths — a still-shared arena
(some clone or handle is alive) and recycled storage too big for the
current cap:

```mermaid
flowchart TD
    p["Document::parse_with_buffers(input, options, buffers)"] --> t{"recycled arena present
and within the arena cap?"}
    t -- "yes" --> reuse["take it: chunks, slabs, and
scratch already allocated"]
    t -- "no" --> fresh["Arena::new — fresh chunks"]
    reuse --> doc["Document"]
    fresh --> doc
    doc --> use["read, edit, serialize, respond"]
    use --> r{"doc.recycle(&mut buffers):
Arc::try_unwrap"}
    r -- "last reference" --> reset["arena.reset(): clear nodes, slabs,
foreign refs; keep chunk capacity"]
    reset --> back["buffers.arena = Some(arena)"]
    back --> p
    r -- "still shared" --> dropped["returns false: the document
drops normally"]
    dropped --> p
```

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
