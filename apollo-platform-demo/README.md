# apollo-platform-demo

An MCP (Model Context Protocol) server for discovering and integrating Apollo platform crates. Connect this server to an MCP client (like Claude Desktop) to get AI-assisted help adding Apollo libraries to your Rust projects.

The server provides crate information, feature documentation, and dependency specifications. Your AI assistant uses this information to guide you through adding the right crates to your project's `Cargo.toml` and writing the integration code.

## Running the Server

```bash
# With default config (config.yaml)
cargo run -p apollo-platform-demo

# With custom config
cargo run -p apollo-platform-demo -- --config my-config.yaml
```

The server exposes:
- **MCP endpoint**: `http://127.0.0.1:8080/mcp` (Streamable HTTP transport)
- **Health check**: `http://127.0.0.1:8080/health`

## MCP Tools

### `list_crates`

List all available Apollo platform crates, optionally filtered by category.

**Parameters:**
- `category` (optional): Filter by `core`, `caching`, `clients`, `middleware`, or `observability`

### `get_crate_info`

Get detailed information about a specific crate including features, dependencies, and usage examples.

**Parameters:**
- `name` (required): Crate name (e.g., `apollo-errors`, `apollo-configuration`)

### `get_dependencies`

Generate Cargo.toml dependency entries for selected crates.

**Parameters:**
- `crates` (required): List of crate names
- `include_features` (optional, default: true): Include default feature specifications

## Configuration

Create a `config.yaml` file:

```yaml
listen:
  address: "127.0.0.1"
  port: 8080

health:
  path: "/health"

mcp:
  path: "/mcp"
```

All fields have sensible defaults and can be omitted.

## Connecting an MCP Client

### Claude Desktop

Add to your Claude Desktop MCP configuration:

```json
{
  "mcpServers": {
    "apollo-platform": {
      "url": "http://127.0.0.1:8080/mcp"
    }
  }
}
```

Then ask Claude questions like:
- "Add structured error handling to my project using Apollo"
- "What Apollo crates should I use for caching?"
- "Help me set up configuration parsing with apollo-configuration"
- "Add the apollo-errors middleware to my axum server"
