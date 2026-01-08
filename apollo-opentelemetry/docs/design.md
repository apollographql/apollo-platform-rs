# Apollo Telemetry Design

## Overview

The apollo-telemetry crate provides unified telemetry for Apollo platform services. It covers all three pillars of observability:

- **Logs** - Structured logging via the `log` crate
- **Metrics** - Quantitative measurements via OpenTelemetry metrics
- **Traces** - Distributed tracing via OpenTelemetry traces

### Philosophy

1. **Standard interfaces** - Use `log` crate for logging, allowing any library to emit logs without coupling to a specific backend
2. **OpenTelemetry native** - All telemetry data flows through OpenTelemetry for consistent export to APMs
3. **Development-friendly** - Pretty-printed output to stdout for local development
4. **Production-ready** - OTLP export to any OpenTelemetry-compatible APM

### Why `log` instead of `tracing`?

The `tracing` crate conflates two concerns: structured logging and distributed tracing. This design separates them:

- **Logging** uses the `log` crate - the standard Rust logging facade
- **Tracing** uses OpenTelemetry spans directly

Benefits:
- **Dynamic attributes** - `log` supports runtime-determined key-value pairs; `tracing` requires all fields to be known at compile time
- **No `tracing-opentelemetry`** - the `tracing-opentelemetry` bridge has historically been problematic (memory leaks, performance issues, incorrect span handling)
- **Clearer mental model** - logs are logs, traces are traces
- **Better APM integration** - logs appear as proper log records, not span events
- **Simpler API** - `log::info!()` is familiar to all Rust developers
- **Library compatibility** - all crates using `log` automatically participate

### Logs vs Span Events

Logs and span events serve different purposes:

| Aspect | Logs | Span Events |
|--------|------|-------------|
| **Scope** | Application-level | Request-level |
| **Purpose** | Operational visibility, startup/shutdown | Request-scoped observations within a trace |
| **Sampling** | Not sampled | Sampled with the parent span |
| **Correlation** | Independent (can add trace ID) | Always attached to a span |

**Guidelines:**

- **Span events** for request-level logging - anything that happens during request processing
- **Logs** for application-level concerns - startup, shutdown, configuration, background tasks

Span events inherit the span's sampling decision, so they can be:

1. **Sampled in-app** - only record events for sampled traces
2. **Sampled at OTel Collector** - head sampling based on attributes
3. **Tail-sampled at OTel Collector** - keep events only for error traces or slow requests

---

## Architecture

```
┌─────────────────────────────────────────────────────────────────┐
│                        Application Code                          │
├─────────────────────────────────────────────────────────────────┤
│  log::info!()     │  meter.counter()   │  tracer.start_span()   │
└────────┬──────────┴─────────┬──────────┴────────────┬───────────┘
         │                    │                       │
         ▼                    ▼                       ▼
┌─────────────────┐  ┌─────────────────┐  ┌─────────────────────┐
│ OpenTelemetry   │  │ OpenTelemetry   │  │ OpenTelemetry       │
│ Log Appender    │  │ MeterProvider   │  │ TracerProvider      │
│ (log bridge)    │  │                 │  │                     │
└────────┬────────┘  └────────┬────────┘  └──────────┬──────────┘
         │                    │                      │
         └────────────────────┼──────────────────────┘
                              │
                              ▼
                    ┌───────────────────┐
                    │    Exporters      │
                    ├───────────────────┤
                    │ • PrettyExporter  │  (stdout, development)
                    │ • OTLP Exporter   │  (production APMs)
                    │ • Vendor-specific │  (NewRelic, Datadog, etc.)
                    └───────────────────┘
```

---

## Logging

Logging uses the `log` crate bridged to OpenTelemetry via `opentelemetry-appender-log`.

### Log Level Mapping

| log Level | OpenTelemetry Severity |
|-----------|------------------------|
| Error     | 17 (ERROR)             |
| Warn      | 13 (WARN)              |
| Info      | 9 (INFO)               |
| Debug     | 5 (DEBUG)              |
| Trace     | 1 (TRACE)              |

---

## Metrics

OpenTelemetry metrics with periodic export. Supports:

- **Counter** - monotonically increasing values (e.g., total requests)
- **Histogram** - distribution of values (e.g., request latency)
- **Gauge** - current point-in-time values (e.g., active connections)

---

## Tracing (Distributed Traces)

OpenTelemetry traces with W3C trace context propagation. Supports:

- Automatic span creation via Tower middleware
- Manual span creation for custom instrumentation
- Context propagation across service boundaries

---

## Exporters

### Pretty Exporter (Development)

A custom exporter that pretty-prints telemetry to stdout with colors.

**Example output:**

```
2024-01-15T10:30:45.123Z INFO  server   Server listening on 0.0.0.0:8080
2024-01-15T10:30:46.456Z INFO  http     GET /api/users 200 12ms
2024-01-15T10:30:47.789Z WARN  auth     Token expires in 5 minutes user_id=123
2024-01-15T10:30:48.012Z ERROR db       Connection pool exhausted
```

### OTLP Exporter (Production)

Standard OpenTelemetry Protocol exporter for production APMs.

---

## Configuration

Telemetry is configured via the application's configuration file. The `apollo-configuration` crate handles parsing.

### Configuration Schema

```yaml
telemetry:
  # Resource attributes (attached to all telemetry)
  resource:
    service.name: my-service
    service.version: 1.0.0
    deployment.environment: production
    # Custom attributes
    team: platform
    region: ${AWS_REGION}

  # Context propagation
  propagation:
    - tracecontext                 # W3C Trace Context (default)
    - baggage                      # W3C Baggage

  # Logging configuration
  logs:
    level: info                    # trace, debug, info, warn, error
    exporter: otlp                 # stdout, otlp, newrelic, datadog, honeycomb, grafana
    format: json                   # json, pretty (stdout only)

  # Metrics configuration
  metrics:
    enabled: true
    exporter: otlp
    interval: 60s                  # Export interval

  # Tracing configuration
  traces:
    enabled: true
    exporter: otlp

  # Exporter configuration
  exporters:
    otlp:
      endpoint: http://localhost:4317
      headers:
        Authorization: Bearer ${OTEL_TOKEN}
      sampling:
        strategy: ratio            # always, never, ratio, parent_based
        ratio: 0.1                 # Sample 10% of traces
```

### Sampling

Sampling is configured per-exporter, allowing different strategies for different backends.

| Strategy | Description |
|----------|-------------|
| `always` | Sample all traces (100%) |
| `never` | Sample no traces (0%) |
| `ratio` | Sample a percentage of traces |
| `parent_based` | Respect parent span's sampling decision |
| `delegate` | Delegate sampling to backend (e.g., Datadog Agent) |

```yaml
exporters:
  otlp:
    endpoint: http://localhost:4317
    sampling:
      strategy: ratio
      ratio: 0.1                   # 10% of traces

  datadog-native:
    agent_endpoint: http://localhost:8126
    sampling:
      strategy: delegate           # Let Datadog Agent decide
```

### Resource Attributes

Resource attributes identify the service and are attached to all telemetry data. Common attributes:

| Attribute | Description |
|-----------|-------------|
| `service.name` | Logical name of the service |
| `service.version` | Version of the service |
| `deployment.environment` | Environment (production, staging, dev) |
| `service.instance.id` | Unique instance identifier |
| `host.name` | Hostname |
| `cloud.provider` | Cloud provider (aws, gcp, azure) |
| `cloud.region` | Cloud region |
| `k8s.namespace.name` | Kubernetes namespace |
| `k8s.pod.name` | Kubernetes pod name |

### Context Propagation

Propagation formats determine how trace context is transmitted across service boundaries.

| Format | Description |
|--------|-------------|
| `tracecontext` | W3C Trace Context (recommended, default) |
| `baggage` | W3C Baggage for custom context |
| `b3` | Zipkin B3 format |
| `b3multi` | Zipkin B3 multi-header format |
| `jaeger` | Jaeger native format |
| `xray` | AWS X-Ray format |
| `datadog` | Datadog native format |

**Example - Multiple propagators:**

```yaml
telemetry:
  propagation:
    - tracecontext
    - baggage
    - b3                           # For Zipkin compatibility
```

---

## Vendor-Specific Configuration

### New Relic

```yaml
telemetry:
  logs:
    exporter: newrelic
  metrics:
    exporter: newrelic
  traces:
    exporter: newrelic
  exporters:
    newrelic:
      api_key: ${NEW_RELIC_LICENSE_KEY}
      region: us                   # us, eu
      sampling:
        strategy: ratio
        ratio: 0.1
```

### Datadog (Native)

Uses Datadog's native protocol via the Datadog Agent. Supports agent-side sampling.

```yaml
telemetry:
  propagation:
    - datadog
    - tracecontext
  logs:
    exporter: datadog-native
  metrics:
    exporter: datadog-native
  traces:
    exporter: datadog-native
  exporters:
    datadog-native:
      agent_endpoint: http://localhost:8126
      sampling:
        strategy: delegate         # Let Datadog Agent decide
      # Measured spans for APM analytics
      measured_spans:
        - http.request
        - db.query
        - graphql.execute
```

### Datadog (OTLP)

Uses OTLP protocol to send to Datadog. Requires Datadog Agent 7.32+ or direct API ingestion.

```yaml
telemetry:
  propagation:
    - datadog
    - tracecontext
  logs:
    exporter: datadog-otlp
  metrics:
    exporter: datadog-otlp
  traces:
    exporter: datadog-otlp
  exporters:
    datadog-otlp:
      # Via Datadog Agent OTLP endpoint
      endpoint: http://localhost:4317
      # Or direct to Datadog API
      # endpoint: https://api.datadoghq.com
      # api_key: ${DD_API_KEY}
      site: datadoghq.com          # datadoghq.com, datadoghq.eu, etc.
      sampling:
        strategy: delegate         # Let Datadog Agent decide
      # Measured spans for APM analytics
      measured_spans:
        - http.request
        - db.query
        - graphql.execute
```

### Datadog Measured Spans

Measured spans generate metrics for Datadog APM analytics (latency percentiles, request counts, error rates). By default, only top-level spans are measured. Configure `measured_spans` to measure additional span types.

| Span Name | Description |
|-----------|-------------|
| `http.request` | HTTP server requests |
| `http.client` | HTTP client requests |
| `db.query` | Database queries |
| `cache.command` | Cache operations |
| `graphql.execute` | GraphQL execution |
| `grpc.server` | gRPC server calls |
| `grpc.client` | gRPC client calls |

### Datadog Agent Communication

When sending traces to the Datadog Agent (both native and OTLP exporters), spans include these metrics:

| Metric | Description |
|--------|-------------|
| `_sampling_priority_v1` | Sampling decision (see below) |
| `_dd.measured` | Whether span generates APM metrics (0 or 1) |

**Sampling priority values:**

| Value | Name | Description |
|-------|------|-------------|
| `-1` | User Reject | User explicitly requested drop |
| `0` | Auto Reject | Sampler decided to drop |
| `1` | Auto Keep | Sampler decided to keep |
| `2` | User Keep | User explicitly requested keep |

**Strategy → Priority mapping:**

| Strategy | Priority Set |
|----------|--------------|
| `always` | `2` (User Keep) |
| `never` | `-1` (User Reject) |
| `ratio` | `1` (Auto Keep) or `0` (Auto Reject) |
| `delegate` | `1` initially, adjusted by agent response |
| `parent_based` | Inherited from propagated context |

**Priority and propagation:**

When using Datadog propagation, the sampling priority is transmitted via the `x-datadog-sampling-priority` header. Services should respect incoming priorities:

- **User priorities (`-1`, `2`)** - Always respected across service boundaries
- **Auto priorities (`0`, `1`)** - Can be overridden by local sampling decisions

With `parent_based` strategy, the incoming priority determines the local decision:

```yaml
telemetry:
  propagation:
    - datadog
    - tracecontext
  exporters:
    datadog-native:
      sampling:
        strategy: parent_based     # Respect incoming priority
        fallback: ratio            # If no parent, use ratio sampling
        ratio: 0.1
```

**Sampling flow:**

1. **Trace submission** - Tracer sends traces with `_sampling_priority_v1` metric
2. **Agent response** - Agent returns sampling rate adjustments in HTTP response headers
3. **Rate adjustment** - Tracer applies new rates to subsequent traces

This enables Datadog's Ingestion Controls to manage trace volume across all services.

```yaml
exporters:
  datadog-native:
    agent_endpoint: http://localhost:8126
    sampling:
      strategy: delegate
      # Initial rate before first agent response (default: 1.0)
      initial_rate: 1.0
    measured_spans:
      - http.request              # Sets _dd.measured=1 on these spans

  datadog-otlp:
    endpoint: http://localhost:4317
    sampling:
      strategy: delegate
    measured_spans:
      - http.request
```

### Honeycomb

```yaml
telemetry:
  logs:
    exporter: honeycomb
  metrics:
    exporter: honeycomb
  traces:
    exporter: honeycomb
  exporters:
    honeycomb:
      api_key: ${HONEYCOMB_API_KEY}
      dataset: my-service
      sampling:
        strategy: ratio
        ratio: 0.1
```

### Grafana Cloud

```yaml
telemetry:
  logs:
    exporter: grafana
  metrics:
    exporter: grafana
  traces:
    exporter: grafana
  exporters:
    grafana:
      endpoint: https://otlp-gateway-prod-us-central-0.grafana.net/otlp
      instance_id: ${GRAFANA_INSTANCE_ID}
      api_key: ${GRAFANA_API_KEY}
      sampling:
        strategy: ratio
        ratio: 0.1
```

### Local Development (stdout)

```yaml
telemetry:
  logs:
    exporter: stdout
    format: pretty
  metrics:
    enabled: false
  traces:
    enabled: false
```

### Development with Tracing (stdout)

```yaml
telemetry:
  logs:
    exporter: stdout
    format: pretty
  metrics:
    exporter: stdout
  traces:
    exporter: stdout
  exporters:
    stdout:
      sampling:
        strategy: always           # Sample everything in dev
```

---

## OTel Collector Configuration

For advanced sampling and routing, use an OpenTelemetry Collector.

### Tail Sampling

Keep 100% of error traces and slow requests, sample 10% of normal traffic:

```yaml
processors:
  tail_sampling:
    policies:
      - name: errors-policy
        type: status_code
        status_code: {status_codes: [ERROR]}
      - name: slow-requests
        type: latency
        latency: {threshold_ms: 1000}
      - name: sample-remainder
        type: probabilistic
        probabilistic: {sampling_percentage: 10}
```

### Head Sampling by Attribute

Sample based on request attributes:

```yaml
processors:
  probabilistic_sampler:
    sampling_percentage: 100
    attribute_source: record
    from_attribute: sampling.priority
```

### Routing to Multiple Backends

Send traces to one APM, metrics to another:

```yaml
exporters:
  otlp/traces:
    endpoint: https://trace-backend.example.com:4317
  otlp/metrics:
    endpoint: https://metrics-backend.example.com:4317

service:
  pipelines:
    traces:
      exporters: [otlp/traces]
    metrics:
      exporters: [otlp/metrics]
```

---

## Implementation Checklist

- [ ] `PrettyLogExporter` - stdout exporter with colors
- [ ] `PrettySpanExporter` - stdout span exporter for dev
- [ ] `PrettyMetricExporter` - stdout metric exporter for dev
- [ ] `TelemetryConfig` - configuration struct
- [ ] `init_telemetry()` - unified initialization
- [ ] `TelemetryLayer` - Tower middleware for HTTP tracing
- [ ] Vendor exporter integrations (NewRelic, Datadog, etc.)
- [ ] Context propagation utilities
- [ ] Shutdown handling
