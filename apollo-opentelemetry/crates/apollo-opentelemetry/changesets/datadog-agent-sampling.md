---
type: feat
description: give every trace a Datadog sampling priority
---

With a Datadog exporter configured, every span is tagged with a Datadog sampling priority
(`_sampling_priority_v1`), and Datadog keeps only the traces with a positive priority.

The configured sampler still decides which traces are sampled: other exporters receive exactly
the traces it keeps, as before. The Datadog priority starts from that decision, and changes only
what Datadog keeps: a priority received from an upstream service, including a user keep (`2`)
or reject (`-1`), is kept for the whole trace.

Priorities need the `datadog-otlp` feature, which is on by default.
