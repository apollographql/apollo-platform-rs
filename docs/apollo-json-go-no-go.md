# apollo-json: benchmark-gate decision

**Decision: GO.** Build the crate as a sonic-rs fork per the recorded
foundation and ownership-model decisions. The evidence base is the baseline
benchmark run, the memory profile, and the spike prototypes; the crate-level
gates (below) re-run against the real implementation before any router
integration.

> **Implementation outcome** (recorded after the crate was built): the crate
> ended up as a from-scratch pure-Rust implementation with NEON string
> scanning on aarch64 (portable fallback elsewhere) rather than a sonic-rs
> fork. The arena/sharing/mutation model followed the decisions below; the
> from-scratch parser met the gate envelope on the recorded runs
> (`RESULTS.md`, `MEMORY.md`), so forking sonic-rs has not been necessary.
> sonic-rs remains a measured baseline in the harness.

Evidence documents:
[requirements](./apollo-json-requirements.md) ·
[Q1 foundation](./apollo-json-q1-parser-foundation.md) ·
[Q2–Q4 ownership model](./apollo-json-q2-q4-ownership-model.md) ·
[Q5 wasm API](./apollo-json-q5-wasm-mutation-api.md) ·
recorded runs in `apollo-json/crates/apollo-json-benchmarks`
(`RESULTS.md`, `MEMORY.md`).

## Why go

**The floor is already high.** Raw sonic-rs — before any of the design's
zero-copy or sharing wins — beats today's stack on the pass-through path
(B1, zero mutation, Apple M3 Max):

| fixture | serde_json_bytes | raw sonic-rs |
|---|---|---|
| entity_heavy/1MB | 4.73 ms | 1.78 ms (2.7x) |
| entity_heavy/10MB | 48.7 ms | 18.4 ms (2.6x) |
| string_escape_free/10MB | 8.87 ms | 3.40 ms (2.6x) |
| number_heavy/1MB | 3.82 ms | 2.90 ms (1.3x) |

```mermaid
xychart-beta
    title "Raw sonic-rs speedup over serde_json_bytes, B1 zero-mutation (x, higher is better)"
    x-axis ["entity_heavy/1MB", "entity_heavy/10MB", "escape_free/10MB", "number_heavy/1MB"]
    y-axis "speedup, x" 0 --> 3
    bar [2.7, 2.6, 2.6, 1.3]
```

With lazy raw-span numbers (the Q4 decision, measured on sonic-rs) the
number-heavy rows improve a further ~2.2–2.4x.

**Resident memory strongly favors the arena model.** Parsed-document
residency is 1–5x input for the arena representation vs 10–18x for
`serde_json_bytes` (97x on deeply nested documents). See `MEMORY.md`.

**The sharing and ownership semantics are proven, not assumed.** On stock
sonic-rs and on the COW prototype: subtree handles from three separately
parsed documents composed into one document, each source arena kept alive
through the composition alone and released independently; mutation of an
already-shared document isolated in both directions; handles cross threads;
untouched documents round-trip byte-identically with raw-number spans.

## What the fork must fix (and how we know it is fixable)

- **Merge (B2) is where raw sonic-rs loses today**: 7.75 ms vs 2.91 ms for
  `serde_json_bytes` on overlapping-entities/1MB, because its mutation layer
  converts arena nodes into per-node `Arc`'d hash maps. The replacement
  mutation layer (flat vectors, in-place-when-unique, builder API) merged the
  same 8-chunk workload in 1.65 ms in the Q3 prototype — with structural
  sharing instead of the baselines' deep copies.
- **Parse memory: peak, not just resident.** sonic-rs pre-allocates 8x-input
  scratch per parse above ~400 KB and doubles arena chunks; peak sits ~9x
  above resident from 1 MB up. The fork replaces both with fixed-size chunk
  growth (R1's bounded growth policy); B6 verifies it.
- **Unbounded parse recursion** (stack-overflow abort demonstrated): the fork
  parses iteratively with a configurable depth cap; C6 verifies it.
- **Conversion tax is real** (B4: 6.3 ms to legacy for entity_heavy/1MB) —
  acceptable only because conversion is per-stage on-registration (R9);
  deployments without legacy extensions at a stage pay zero.

## Conditions carried into the crate gates

Go for building the crate, not for router integration. Before integration is
scoped, the full gate re-runs against the real implementation:

- B1–B4 across the full matrix: beat `serde_json_bytes` on B1/B2, and stay
  within the recorded raw-parser envelope on parse.
- B5 pinning with `detach()`, and B6 peak-vs-resident (bounded growth).
- The correctness gate C1–C8, including the C3 sharing-algebra scenarios
  (N≥3 composition, mutation-after-share in both directions).

### Correctness-gate standing

C1–C8 are implemented and running locally against the real crate — fuzz
targets (raw-byte, differential vs serde_json, structure-aware op
sequences), the JSONTestSuite differential corpus, proptest sharing-algebra
properties, a Miri-clean suite with a local ASan run, a concurrency audit
(no hand-rolled synchronization; loom out of scope) backed by a threaded
stress test, and the adversarial input suite. See the benchmarks crate
README ("Correctness gate status") for the run commands and per-gate map.

Remaining before integration is scoped, all CI-side:

- continuous fuzzing of the three targets with persisted corpora;
- ASan + LSan on Linux (LeakSanitizer does not run on macOS, and arena
  leaks are invisible without it);
- x86-64 (SSE2) string-scanner parity and an x86 recording of the
  benchmark matrix — all local numbers are Apple-silicon (NEON).
