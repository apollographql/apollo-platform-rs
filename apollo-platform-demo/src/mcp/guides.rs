//! Task-oriented integration guides for Apollo platform crates.

use serde::{Deserialize, Serialize};

/// A code example within a guide.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
struct Example {
    /// Title describing what this example shows.
    title: String,
    /// The code snippet.
    code: String,
}

/// An integration guide for a specific task.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub(super) struct Guide {
    /// Unique identifier (e.g., "error-handling").
    id: String,
    /// Human-readable title.
    title: String,
    /// Brief description of what this guide covers.
    description: String,
    /// Questions Claude should ask to clarify requirements.
    questions: Vec<String>,
    /// Crates involved in this guide.
    crates: Vec<String>,
    /// Installation instructions (Cargo.toml additions, etc.).
    installation: String,
    /// Best practices for this integration.
    best_practices: Vec<String>,
    /// Code examples.
    examples: Vec<Example>,
    /// IDs of related guides.
    related: Vec<String>,
    /// Search keywords for matching this guide.
    #[serde(skip_serializing)]
    keywords: Vec<String>,
}

/// Summary of a guide for listing.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub(super) struct GuideSummary {
    id: String,
    title: String,
    description: String,
}

impl From<&Guide> for GuideSummary {
    fn from(guide: &Guide) -> Self {
        Self {
            id: guide.id.clone(),
            title: guide.title.clone(),
            description: guide.description.clone(),
        }
    }
}

/// Returns all available guides.
pub(super) fn all_guides() -> Vec<Guide> {
    vec![
        getting_started_guide(),
        error_handling_guide(),
        configuration_guide(),
        caching_guide(),
        http_middleware_guide(),
        observability_guide(),
    ]
}

/// Look up a guide by ID.
pub(super) fn get_guide_by_id(id: &str) -> Option<Guide> {
    all_guides().into_iter().find(|g| g.id == id)
}

/// Search guides by keyword/task.
pub(super) fn search_guides(query: &str) -> Vec<Guide> {
    let query_lower = query.to_lowercase();
    let query_words: Vec<&str> = query_lower.split_whitespace().collect();

    all_guides()
        .into_iter()
        .filter(|g| {
            // Check title, description, and keywords
            let text = format!(
                "{} {} {}",
                g.title.to_lowercase(),
                g.description.to_lowercase(),
                g.keywords.join(" ").to_lowercase()
            );
            query_words.iter().any(|word| text.contains(word))
        })
        .collect()
}

fn getting_started_guide() -> Guide {
    Guide {
        id: "getting-started".to_string(),
        title: "Getting Started with Apollo Platform".to_string(),
        description: "Identify which Apollo platform crates you need for your project.".to_string(),
        questions: vec![
            "What type of application are you building? (web server, CLI, library, etc.)".to_string(),
            "Do you need structured error handling with multiple output formats?".to_string(),
            "Do you need YAML/JSON configuration parsing?".to_string(),
            "Do you need caching? (in-memory, Redis, or both)".to_string(),
            "Are you building an HTTP service that needs middleware? (compression, CORS, auth, rate limiting)".to_string(),
            "Do you need observability? (tracing, metrics, OpenTelemetry)".to_string(),
        ],
        crates: vec![],
        installation: "Based on your answers, see the specific guides for each capability.".to_string(),
        best_practices: vec![
            "Start with apollo-errors and apollo-configuration as your foundation.".to_string(),
            "Add middleware crates incrementally as needed.".to_string(),
            "Use workspace dependencies to keep versions consistent across your project.".to_string(),
        ],
        examples: vec![],
        related: vec![
            "error-handling".to_string(),
            "configuration".to_string(),
            "caching".to_string(),
            "http-middleware".to_string(),
            "observability".to_string(),
        ],
        keywords: vec![
            "start".to_string(),
            "begin".to_string(),
            "new".to_string(),
            "project".to_string(),
            "setup".to_string(),
            "init".to_string(),
            "which".to_string(),
            "what".to_string(),
            "recommend".to_string(),
        ],
    }
}

fn error_handling_guide() -> Guide {
    Guide {
        id: "error-handling".to_string(),
        title: "Error Handling with apollo-errors".to_string(),
        description: "Add structured error handling with automatic format conversion (JSON, GraphQL, HTML, text).".to_string(),
        questions: vec![
            "Are you using axum, actix-web, or another framework?".to_string(),
            "Do you need GraphQL-compatible error responses?".to_string(),
            "Do you want automatic content negotiation based on Accept header?".to_string(),
            "Do you need to include custom metadata/extensions in errors?".to_string(),
        ],
        crates: vec!["apollo-errors".to_string()],
        installation: r#"Add to your Cargo.toml:

```toml
[dependencies]
apollo-errors = { version = "*", features = ["tower"] }
```

The `tower` feature enables the HTTP middleware layer for automatic error rendering."#.to_string(),
        best_practices: vec![
            "Define error types per module using #[derive(Debug, Error, Diagnostic)].".to_string(),
            "Use diagnostic codes (#[diagnostic(code(...))]) for machine-readable error identification.".to_string(),
            "Add #[http_status(NNN)] to set appropriate HTTP status codes.".to_string(),
            "Use #[extension] on fields to include them in the error response extensions.".to_string(),
            "Place ErrorLayer early in your middleware stack to catch errors from all inner services.".to_string(),
        ],
        examples: vec![
            Example {
                title: "Define an error type".to_string(),
                code: r#"use apollo_errors::{Error, miette::Diagnostic};

#[derive(Debug, Error, Diagnostic)]
pub enum ApiError {
    #[error("Resource not found: {resource}")]
    #[diagnostic(code(api::not_found))]
    #[http_status(404)]
    NotFound {
        #[extension]
        resource: String,
    },

    #[error("Invalid request: {reason}")]
    #[diagnostic(code(api::bad_request))]
    #[http_status(400)]
    BadRequest {
        #[extension]
        reason: String,
    },
}"#.to_string(),
            },
            Example {
                title: "Add ErrorLayer middleware (axum)".to_string(),
                code: r#"use apollo_errors::tower_http::ErrorLayer;
use axum::Router;
use tower::ServiceBuilder;

let middleware = ServiceBuilder::new()
    .layer(ErrorLayer::new());

let app = Router::new()
    .route("/api", get(handler))
    .layer(middleware);"#.to_string(),
            },
        ],
        related: vec!["configuration".to_string(), "observability".to_string()],
        keywords: vec![
            "error".to_string(),
            "errors".to_string(),
            "exception".to_string(),
            "diagnostic".to_string(),
            "handling".to_string(),
            "json".to_string(),
            "graphql".to_string(),
            "html".to_string(),
            "response".to_string(),
            "status".to_string(),
            "code".to_string(),
        ],
    }
}

fn configuration_guide() -> Guide {
    Guide {
        id: "configuration".to_string(),
        title: "Configuration with apollo-configuration".to_string(),
        description: "Parse YAML configuration with JSON schema validation, defaults, and environment variable expansion.".to_string(),
        questions: vec![
            "Is the project using Rust 2024 edition? (required for apollo-configuration)".to_string(),
            "Does the config contain secrets that should use environment variables?".to_string(),
            "Are there fields that should be validated (ranges, patterns, lengths)?".to_string(),
        ],
        crates: vec!["apollo-configuration".to_string()],
        installation: r#"Add to Cargo.toml:

```toml
[dependencies]
apollo-configuration = "*"
miette = { version = "7", features = ["fancy"] }
```

**Requirement**: Rust 2024 edition in Cargo.toml:
```toml
[package]
edition = "2024"
```"#.to_string(),
        best_practices: vec![
            "All fields are optional by default and use Default::default() when omitted.".to_string(),
            "Use #[config(required)] for fields that must be provided by the user.".to_string(),
            "Use #[config(default = value)] for non-Default types or custom defaults.".to_string(),
            "Use #[config(default = function_name())] to call a function for the default.".to_string(),
            "Environment variables use ${env.VAR_NAME} syntax with optional defaults: ${env.VAR:-fallback}.".to_string(),
            "Validation attributes: #[config(range(min=0, max=100))], #[config(length(min=1, max=256))], #[config(pattern(r\"^\\d+$\"))].".to_string(),
            "For enums, mark one variant with #[config(default)] to make the enum implement Default.".to_string(),
            "Use apollo-redaction for sensitive fields like passwords or API keys.".to_string(),
        ],
        examples: vec![
            Example {
                title: "Complete config module (src/config.rs)".to_string(),
                code: r#"use std::path::Path;
use apollo_configuration::{configuration, parse_yaml, ParseYamlOptions};
use miette::{Context, IntoDiagnostic, Result};

#[configuration]
pub struct Config {
    pub server: ServerConfig,
    pub database: DatabaseConfig,
}

#[configuration]
pub struct ServerConfig {
    #[config(default = default_address())]
    pub address: String,

    #[config(default = 8080)]
    #[config(range(min = 1, max = 65535))]
    pub port: u16,
}

#[configuration]
pub struct DatabaseConfig {
    /// Database URL - use ${env.DATABASE_URL} in config file
    #[config(required)]
    pub url: String,

    #[config(default = 10)]
    #[config(range(min = 1, max = 100))]
    pub pool_size: u32,
}

fn default_address() -> String {
    "127.0.0.1".to_string()
}

impl Config {
    pub fn load(path: &Path) -> Result<Self> {
        let contents = std::fs::read_to_string(path)
            .into_diagnostic()
            .wrap_err_with(|| format!("failed to read config: {}", path.display()))?;

        parse_yaml(&contents, &ParseYamlOptions::default())
            .map_err(|e| miette::miette!("{e}"))
            .wrap_err("failed to parse config")
    }
}"#.to_string(),
            },
            Example {
                title: "Corresponding config.yaml file".to_string(),
                code: r#"# config.yaml
server:
  address: "0.0.0.0"
  port: 3000

database:
  # Environment variable with fallback
  url: "${env.DATABASE_URL:-postgres://localhost/myapp}"
  pool_size: 20"#.to_string(),
            },
            Example {
                title: "Enum configuration with default variant".to_string(),
                code: r#"use apollo_configuration::configuration;

#[configuration]
#[derive(PartialEq, Eq)]
pub enum LogLevel {
    Debug,
    #[config(default)]
    Info,
    Warn,
    Error,
}

#[configuration]
pub struct LogConfig {
    pub level: LogLevel,  // Defaults to Info if omitted
}"#.to_string(),
            },
            Example {
                title: "Generate JSON schema for documentation".to_string(),
                code: r#"use apollo_configuration::export_json_schema;

fn main() {
    let schema = export_json_schema::<Config>();
    println!("{}", serde_json::to_string_pretty(&schema).unwrap());
}"#.to_string(),
            },
        ],
        related: vec!["error-handling".to_string()],
        keywords: vec![
            "config".to_string(),
            "configuration".to_string(),
            "yaml".to_string(),
            "settings".to_string(),
            "options".to_string(),
            "parse".to_string(),
            "environment".to_string(),
            "env".to_string(),
            "default".to_string(),
            "validation".to_string(),
            "schema".to_string(),
            "json schema".to_string(),
        ],
    }
}

fn caching_guide() -> Guide {
    Guide {
        id: "caching".to_string(),
        title: "Caching with apollo-cache".to_string(),
        description: "Add caching to your application with in-memory LRU or Redis backends."
            .to_string(),
        questions: vec![
            "Do you need distributed caching (multiple instances sharing cache)?".to_string(),
            "What's your expected cache size and eviction strategy?".to_string(),
            "Do you need TTL (time-to-live) support for cached items?".to_string(),
            "Are you caching simple values or complex serializable objects?".to_string(),
        ],
        crates: vec![
            "apollo-cache".to_string(),
            "apollo-cache-memory".to_string(),
            "apollo-cache-redis".to_string(),
        ],
        installation: r#"Add to your Cargo.toml:

For in-memory caching only:
```toml
[dependencies]
apollo-cache = "*"
apollo-cache-memory = "*"
```

For Redis-backed distributed caching:
```toml
[dependencies]
apollo-cache = "*"
apollo-cache-redis = "*"
```

For both (with fallback):
```toml
[dependencies]
apollo-cache = "*"
apollo-cache-memory = "*"
apollo-cache-redis = "*"
```"#
            .to_string(),
        best_practices: vec![
            "Use the Cache trait for abstraction - allows swapping implementations.".to_string(),
            "Set appropriate TTLs to prevent stale data.".to_string(),
            "For high-traffic apps, use memory cache as L1 and Redis as L2.".to_string(),
            "Monitor cache hit rates to tune cache size and TTL.".to_string(),
        ],
        examples: vec![Example {
            title: "In-memory LRU cache".to_string(),
            code: r#"use apollo_cache::Cache;
use apollo_cache_memory::MemoryCache;

let cache = MemoryCache::new(1000); // max 1000 entries

// Store a value
cache.set("user:123", user_data).await?;

// Retrieve a value
if let Some(user) = cache.get("user:123").await? {
    // cache hit
}"#
            .to_string(),
        }],
        related: vec!["configuration".to_string()],
        keywords: vec![
            "cache".to_string(),
            "caching".to_string(),
            "redis".to_string(),
            "memory".to_string(),
            "lru".to_string(),
            "ttl".to_string(),
            "store".to_string(),
            "performance".to_string(),
            "fast".to_string(),
        ],
    }
}

fn http_middleware_guide() -> Guide {
    Guide {
        id: "http-middleware".to_string(),
        title: "HTTP Middleware".to_string(),
        description: "Add compression, CORS, authentication, rate limiting, and other middleware to your HTTP service.".to_string(),
        questions: vec![
            "Do you need response compression? (gzip, brotli, deflate)".to_string(),
            "Do you need CORS support for browser clients?".to_string(),
            "Do you need JWT authentication or other auth middleware?".to_string(),
            "Do you need rate limiting or concurrency control?".to_string(),
            "What HTTP framework are you using? (axum, actix-web, etc.)".to_string(),
        ],
        crates: vec![
            "apollo-compression".to_string(),
            "apollo-cors".to_string(),
            "apollo-authentication".to_string(),
            "apollo-qos".to_string(),
        ],
        installation: r#"Add the middleware you need to your Cargo.toml:

```toml
[dependencies]
# Response compression (gzip, brotli, deflate)
apollo-compression = "*"

# CORS support
apollo-cors = "*"

# JWT authentication
apollo-authentication = "*"

# Rate limiting, timeouts, retries
apollo-qos = "*"
```"#.to_string(),
        best_practices: vec![
            "Order middleware carefully: compression should be outer, auth should be inner.".to_string(),
            "Configure CORS based on your actual frontend origins, not wildcard in production.".to_string(),
            "Set appropriate rate limits based on your capacity and expected traffic patterns.".to_string(),
            "Use timeouts on all external calls to prevent resource exhaustion.".to_string(),
        ],
        examples: vec![
            Example {
                title: "Middleware stack (axum)".to_string(),
                code: r#"use axum::Router;
use tower::ServiceBuilder;
use apollo_errors::tower_http::ErrorLayer;

let middleware = ServiceBuilder::new()
    // Outermost: compression
    // .layer(CompressionLayer::new())
    // Error handling
    .layer(ErrorLayer::new())
    // CORS
    // .layer(CorsLayer::new())
    // Authentication
    // .layer(AuthLayer::new(config))
    // Innermost: rate limiting
    // .layer(RateLimitLayer::new(100, Duration::from_secs(60)));

let app = Router::new()
    .route("/api", get(handler))
    .layer(middleware);"#.to_string(),
            },
        ],
        related: vec!["error-handling".to_string(), "observability".to_string()],
        keywords: vec![
            "middleware".to_string(),
            "http".to_string(),
            "compression".to_string(),
            "gzip".to_string(),
            "brotli".to_string(),
            "cors".to_string(),
            "auth".to_string(),
            "authentication".to_string(),
            "jwt".to_string(),
            "rate".to_string(),
            "limit".to_string(),
            "timeout".to_string(),
            "retry".to_string(),
            "qos".to_string(),
        ],
    }
}

fn observability_guide() -> Guide {
    Guide {
        id: "observability".to_string(),
        title: "Observability with apollo-observability".to_string(),
        description: "Add distributed tracing, metrics, and structured logging with OpenTelemetry integration.".to_string(),
        questions: vec![
            "What observability backend are you using? (Jaeger, Zipkin, OTLP, etc.)".to_string(),
            "Do you need distributed tracing across services?".to_string(),
            "Do you need custom metrics collection?".to_string(),
            "Are you already using the tracing crate?".to_string(),
        ],
        crates: vec!["apollo-observability".to_string()],
        installation: r#"Add to your Cargo.toml:

```toml
[dependencies]
apollo-observability = "*"
tracing = "*"
tracing-subscriber = { version = "*", features = ["env-filter"] }
```"#.to_string(),
        best_practices: vec![
            "Initialize tracing early in main() before any async runtime starts.".to_string(),
            "Use structured fields in spans: info!(user_id = %id, \"processing request\").".to_string(),
            "Propagate trace context across service boundaries.".to_string(),
            "Use appropriate log levels: ERROR for failures, WARN for issues, INFO for significant events, DEBUG for troubleshooting.".to_string(),
            "Add span instrumentation to async functions with #[instrument].".to_string(),
        ],
        examples: vec![
            Example {
                title: "Initialize tracing".to_string(),
                code: r#"use tracing_subscriber::{fmt, layer::SubscriberExt, util::SubscriberInitExt, EnvFilter};

fn init_tracing() {
    tracing_subscriber::registry()
        .with(EnvFilter::try_from_default_env()
            .unwrap_or_else(|_| EnvFilter::new("info")))
        .with(fmt::layer())
        .init();
}"#.to_string(),
            },
            Example {
                title: "Instrument async functions".to_string(),
                code: r#"use tracing::{info, instrument};

#[instrument(skip(db), fields(user_id = %user_id))]
async fn get_user(db: &Database, user_id: i64) -> Result<User, Error> {
    info!("fetching user from database");
    db.find_user(user_id).await
}"#.to_string(),
            },
        ],
        related: vec!["error-handling".to_string(), "http-middleware".to_string()],
        keywords: vec![
            "observability".to_string(),
            "tracing".to_string(),
            "logging".to_string(),
            "metrics".to_string(),
            "opentelemetry".to_string(),
            "otel".to_string(),
            "jaeger".to_string(),
            "zipkin".to_string(),
            "spans".to_string(),
            "telemetry".to_string(),
            "monitoring".to_string(),
            "debug".to_string(),
        ],
    }
}
