# Apollo Platform Demo

A practical example demonstrating how to use the Apollo platform libraries to build an MCP (Model Context Protocol) gateway with JWT-based authorization.

## Platform Crates

### apollo-configuration

Type-safe YAML configuration with JSON Schema generation and environment variable expansion.

- <!-- @readme:config-structs -->[Define configuration structs with `#[configuration]`](src/config/mod.rs#L30-L53) - Derives parsing, validation, and schema generation
- <!-- @readme:parse-yaml -->[Parse YAML with `parse_yaml()`](src/config/mod.rs#L110) - Type-safe parsing with detailed error messages
- <!-- @readme:export-schema -->[Export JSON Schema for IDE autocompletion](src/cli/init.rs#L78) - Generate schema with `export_json_schema::<T>()`

### apollo-cors

Configurable CORS middleware for Tower/Axum applications.

- <!-- @readme:cors-config -->[Add `CorsConfig` to configuration](src/config/mod.rs#L37) - Embeddable CORS configuration type
- <!-- @readme:cors-layer -->[Apply CORS layer to router](src/server/mod.rs#L210) - `CorsLayer::new(config.cors.clone())`
- [Configure policies in YAML](src/cli/config.example.yaml) - Origin allowlists, exposed headers, credentials

### apollo-errors

Structured error handling with HTTP status codes, error catalogs, and Tower middleware.

- <!-- @readme:derive-error -->[Define errors with `#[derive(Error)]`](src/auth/mod.rs#L50-L72) - Auto-generates Display, HTTP status, and catalog registration
- <!-- @readme:extension-field -->[Use `#[extension]` for public fields](src/auth/mod.rs#L63) - Fields exposed in error responses
- <!-- @readme:error-layer -->[ErrorLayer middleware](src/server/mod.rs#L211) - Converts errors to structured HTTP responses
- <!-- @readme:error-catalog -->[Export error catalog](src/cli/errors.rs#L37) - `error_catalog()` for documentation generation

### apollo-redaction

Protect sensitive values from accidental logging exposure.

- <!-- @readme:redacted-type -->[Wrap secrets with `Redacted<T, Strategy>`](src/config/mod.rs#L51) - Type-safe secret protection
- <!-- @readme:unredact -->[Access value with `.unredact()`](src/cli/config.rs#L224) - Explicit unwrapping prevents accidental exposure

### apollo-opentelemetry

OpenTelemetry integration with configuration-driven setup and instrumentation macros.

**Configuration**
- <!-- @readme:telemetry -->[Initialize telemetry from config](src/cli/serve.rs#L33) - `Telemetry::new(config.telemetry.clone())`
- [Console exporter with format options](src/cli/config.example.yaml#L81) - Development-friendly trace output
- [Sampler configuration](src/cli/config.example.yaml#L64) - Control trace sampling rate

**Instrumentation Macros**
- <!-- @readme:traced-fn -->[`#[traced]` function instrumentation](src/mcp/mock/calculator.rs#L56) - Automatic span creation with parameter capture
- <!-- @readme:attr-param -->[`#[attr("key")]` parameter attributes](src/mcp/downstream.rs#L55) - Capture function parameters as span attributes
- <!-- @readme:span-attr -->[`span_attr!` for computed values](src/mcp/mock/weather.rs#L88) - Add attributes during execution

**Tower Middleware**
- <!-- @readme:server-propagation -->[Server propagation](src/server/mod.rs#L194) - Extract trace context from incoming HTTP requests
- <!-- @readme:client-propagation -->[Client propagation](src/mcp/downstream.rs#L75) - Inject trace context into outgoing HTTP requests
- <!-- @readme:traced-layer -->[Traced layer](src/server/mod.rs#L198) - Create spans for tower services with custom attributes
- <!-- @readme:record-result -->[Record result](src/server/mod.rs#L212) - Set span status from service `Ok`/`Err` results

### apollo-opentelemetry-test

Testing utilities for OpenTelemetry instrumentation with automatic isolation.

- <!-- @readme:telemetry-context -->[`TelemetryContext::new()`](src/mcp/mock/calculator.rs#L155) - Isolated span capture per test
- <!-- @readme:assert-span -->[`assert_span!` type-safe assertions](src/mcp/mock/calculator.rs#L165) - Match span names and attributes
- <!-- @readme:assert-spans-snapshot -->[`assert_spans_snapshot!` YAML snapshots](src/mcp/mock/calculator.rs#L179) - Inline snapshot testing

## Architecture~~

```mermaid
flowchart TB
    subgraph Gateway
        subgraph Session["GatewaySession (per user)"]
            subgraph Downstream["DownstreamConnections (lazy)"]
                calc_client["calculator → persistent MCP client"]
                weather_client["weather → persistent MCP client"]
            end
            list["tools/list → persistent connections"]
            call["tools/call → ephemeral connection per call"]
        end
        subgraph Mock["Mock Servers"]
            mock_calc["/mock/calculator (requires calc:use)"]
            mock_weather["/mock/weather (public)"]
        end
    end

    calc_client --> mock_calc
    weather_client --> mock_weather
```

### Key Features

- **Tool aggregation**: Combines tools from multiple downstream MCP servers into a single endpoint
- **JWT authorization**: Filters accessible servers based on JWT claims
- **Persistent connections**: Maintains connections to downstream servers per session for `tools/list`
- **Ephemeral connections**: Creates fresh connections for `tools/call` to ensure proper auth forwarding
- **Lazy initialization**: Downstream connections are created on first access
- **Automatic reconnection**: Failed connections are retried on the next request

## Running the Server

```bash
# With default config (config.yaml)
cargo run -p apollo-platform-demo

# With custom config
cargo run -p apollo-platform-demo -- --config apollo-platform-demo/config.example.yaml
```

## Testing with the Client

The demo includes a built-in client command for testing the server with trace propagation:

```bash
# List available tools
cargo run -p apollo-platform-demo -- client

# Call a specific tool
cargo run -p apollo-platform-demo -- client -t weather/get_weather -a '{"city": "Paris"}'

# Connect to a custom URL
cargo run -p apollo-platform-demo -- client -u http://localhost:8081/mcp
```

The client creates its own telemetry spans that propagate to the server. When both server and client have console trace output enabled, you'll see the complete distributed trace spanning both processes.

## Viewing Traces

The demo is configured with console trace output by default. When you make requests, you'll see colored spans showing the request hierarchy:

```
┌ http.server [Server] http.request.method="POST" url.path="/mcp"
│ ├ mcp.gateway.call_tool [Server] tool.qualified_name="calculator/add"
│ │ ├ mcp.session.call_tool mcp.server="calculator" tool.name="add"
│ │ │ └ mcp.downstream.call_tool [Client] mcp.server="calculator" tool.name="add"
│ │ │   └ mcp.tool tool.name="add" tool.param.a="5" tool.param.b="3" tool.result="8" ✓
│ │ └ ✓
│ └ ✓
└ ✓
```

The output shows:
- Span names and kinds (`[Server]`, `[Client]`, or `Internal`)
- Attributes captured via `#[attr]` and `span_attr!`
- Status indicators: `✓` for success, `✗` for errors

Configure output format in `config.yaml`:
```yaml
telemetry:
  tracer_provider:
    processors:
      - simple:
          exporter:
            console:
              format: auto  # auto, pretty, or json
```

The server exposes:
- **Gateway**: `http://127.0.0.1:8080/mcp` - Aggregates tools from downstream servers
- **Mock calculator**: `http://127.0.0.1:8080/mock/calculator` - Demo MCP server with `add` and `multiply` tools
- **Mock weather**: `http://127.0.0.1:8080/mock/weather` - Demo MCP server with `get_weather` and `get_forecast` tools
- **Health check**: `http://127.0.0.1:8080/health`

## Observability Stack

The demo includes a Docker Compose setup for viewing traces and metrics in Grafana:

```bash
# Start the observability stack
docker compose up -d

# View logs
docker compose logs -f
```

This starts:
- **Grafana**: http://localhost:3000 - Dashboards and trace exploration
- **Tempo**: Trace storage (OTLP on ports 4317/4318)
- **Prometheus**: Metrics storage (OTLP on port 9090)

Update `config.yaml` to send telemetry to the stack:

```yaml
telemetry:
  tracer_provider:
    processors:
      - batch:
          exporter:
            otlp_grpc:
              endpoint: "http://localhost:4317"
  meter_provider:
    readers:
      - periodic:
          interval: 10000
          exporter:
            otlp_http:
              endpoint: "http://localhost:9090/api/v1/otlp"
```

**Viewing traces in Grafana:**
1. Open http://localhost:3000
2. Go to **Explore** → Select **Tempo**
3. Search by trace ID or use TraceQL queries

**Viewing metrics in Grafana:**
1. Go to **Explore** → Select **Prometheus**
2. Query `http_server_request_duration_milliseconds_count` for request counts
3. Use `histogram_quantile(0.95, rate(http_server_request_duration_milliseconds_bucket[5m]))` for p95 latency

## Configuration

Initialize a new configuration with JSON Schema for IDE autocompletion:

```bash
cargo run -p apollo-platform-demo -- init
```

This creates:
- `config.yaml` - Example configuration with documentation comments
- `config.schema.json` - JSON Schema for IDE autocompletion

Open `config.yaml` in VS Code with the YAML extension for autocompletion and validation.

Options:
- `--output <dir>` - Output directory (default: current directory)
- `--config-name <name>` - Config file name (default: `config.yaml`)
- `--schema-name <name>` - Schema file name (default: `config.schema.json`)
- `--force` - Overwrite existing files

## Authentication

The gateway uses JWT tokens for authorization. Include a Bearer token in the Authorization header:

```
Authorization: Bearer <jwt-token>
```

JWT payload should include a `claims` array:

```json
{
  "sub": "user-id",
  "exp": 1234567890,
  "claims": ["calc:use", "other:permission"]
}
```

Users only see tools from servers where they have all required claims. Anonymous access (no token) only grants access to servers with empty `required_claims`.

## Configuring Claude Code

```bash
# Add the gateway to Claude Code with specific claims
cargo run -p apollo-platform-demo -- config claude add --claim calc:use

# Remove the gateway from Claude Code
cargo run -p apollo-platform-demo -- config claude remove
```

The `config claude add` command generates a JWT with the specified claims and configures Claude Code to connect to the gateway.

## Mock Servers

### Calculator (`/mock/calculator`)

Requires the `calc:use` claim.

| Tool | Description | Parameters |
|------|-------------|------------|
| `add` | Add two numbers | `a: i32`, `b: i32` |
| `multiply` | Multiply two numbers | `a: i32`, `b: i32` |

### Weather (`/mock/weather`)

Public (no claims required).

| Tool | Description | Parameters |
|------|-------------|------------|
| `get_weather` | Get current weather | `city: string` |
| `get_forecast` | Get weather forecast | `city: string`, `days: i32` |
| `toggle_forecast` | Toggle forecast tool on/off | none |

Tool names are prefixed with their server name (e.g., `calculator/add`, `weather/get_weather`).
