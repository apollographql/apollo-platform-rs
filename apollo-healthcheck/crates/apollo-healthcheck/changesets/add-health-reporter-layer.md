---
type: feat
description: add HealthReporterLayer tower middleware
---

Introduces `HealthReporterLayer`, `HealthClassifier`, and `HealthClassification` — a tower middleware that automatically drives a `ReadinessSignal` from observed response traffic.

Wrap any inner service with `HealthReporterLayer::new(signal, classifier)`. When the classifier returns `Unhealthy(reason)`, the signal is marked unhealthy using the reason's `Display` representation. Inner service errors are always treated as unhealthy regardless of the classifier. TTL-based auto-recovery handles the transition back to healthy.
