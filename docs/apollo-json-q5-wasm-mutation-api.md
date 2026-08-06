# apollo-json mutation API for wasm guests

Answer to the remaining open question in
[apollo-json-requirements.md](./apollo-json-requirements.md): should the WIT
interface expose JSON mutation as mutating methods on shared document handles
(each returning a new handle), or as a builder resource?

**Decision: a builder resource, mirroring the host API's builder/sealed
split.**

## Shape

- `json-node` — an immutable, shareable handle to a subtree in host memory.
  Guest-held handles pin the subtree's arena (external handles, dropped via
  WIT resource lifetimes; instance drop bounds leaks to the request scope).
- `json-builder` — a mutable document under assembly, uniquely owned by
  construction. Mutating methods (`set`, `remove`, `merge`, `adopt(node)`)
  operate in place and return nothing. `adopt` inserts a reference to an
  existing `json-node` subtree — cross-document sharing, never a copy.
- `builder.seal() -> json-node` — freezes the builder into an immutable,
  shareable handle. Sealing is the only way to get a shareable document out
  of a builder.

## Why not mutating methods returning new handles

Measured on the execution-merge workload (see the ownership-model
measurements): mutation through shared handles degrades ~3x with ~7x the
copy-on-write clones the moment any other live handle references the
in-progress document — and per-mutation returned handles guarantee exactly
that state: after `let d2 = d1.set(...)`, `d1` is still live in the guest's
handle table, so every subsequent mutation path-copies. A guest would get the
degraded path *by default* and silently.

The builder makes the fast path structural: while the builder exists no other
handle can reference its interior, so every mutation is in-place; the cost is
one `seal` call at the end. It also keeps the handle-table lifecycle simple —
one builder resource instead of a new document handle per mutation step.

## Interaction with reads

Reads stay on `json-node` (`get(path)`, iterators, scalar accessors) and are
unaffected: a guest reading a subgraph response holds `json-node` handles
into the host arena and never pays serialization across the boundary. A guest
that wants to modify a document reads from its input `json-node`s, `adopt`s
the subtrees it keeps, writes the fields it changes, and returns the sealed
result.
