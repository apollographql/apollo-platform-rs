//! Apollo platform crate catalog.

use serde::{Deserialize, Serialize};

/// Information about an apollo-platform crate.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub(super) struct CrateInfo {
    /// Crate name (e.g., "apollo-errors").
    name: String,
    /// Brief description of the crate.
    description: String,
    /// Functional category.
    category: CrateCategory,
    /// Available cargo features.
    features: Vec<FeatureInfo>,
    /// Key dependencies.
    dependencies: Vec<String>,
    /// Usage example code.
    #[serde(skip_serializing_if = "Option::is_none")]
    usage_example: Option<String>,
}

/// Information about a crate feature.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
struct FeatureInfo {
    /// Feature name.
    name: String,
    /// What the feature enables.
    description: String,
    /// Whether enabled by default.
    default: bool,
}

/// Crate category for organization.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
enum CrateCategory {
    /// Core infrastructure crates.
    Core,
    /// Caching solutions.
    Caching,
    /// Client abstractions.
    Clients,
    /// HTTP middleware.
    Middleware,
    /// Observability and telemetry.
    Observability,
}

impl std::fmt::Display for CrateCategory {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Core => write!(f, "core"),
            Self::Caching => write!(f, "caching"),
            Self::Clients => write!(f, "clients"),
            Self::Middleware => write!(f, "middleware"),
            Self::Observability => write!(f, "observability"),
        }
    }
}

impl std::str::FromStr for CrateCategory {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_lowercase().as_str() {
            "core" => Ok(Self::Core),
            "caching" => Ok(Self::Caching),
            "clients" => Ok(Self::Clients),
            "middleware" => Ok(Self::Middleware),
            "observability" => Ok(Self::Observability),
            _ => Err(format!("unknown category: {s}")),
        }
    }
}

/// Returns all available apollo-platform crates.
fn all_crates() -> Vec<CrateInfo> {
    vec![
        CrateInfo {
            name: "apollo-errors".to_string(),
            description: "Structured error handling with multi-format output (JSON, GraphQL, HTML, text)".to_string(),
            category: CrateCategory::Core,
            features: vec![
                FeatureInfo {
                    name: "tower".to_string(),
                    description: "Tower HTTP layer integration".to_string(),
                    default: false,
                },
            ],
            dependencies: vec!["miette".to_string(), "thiserror".to_string()],
            usage_example: Some(r#"use apollo_errors::Error;
use miette::Diagnostic;

#[derive(Debug, Error, Diagnostic)]
pub enum AuthError {
    #[error("Invalid credentials")]
    #[diagnostic(code(auth::invalid_credentials))]
    InvalidCredentials,
}"#.to_string()),
        },
        CrateInfo {
            name: "apollo-configuration".to_string(),
            description: "YAML configuration parsing with validation, JSON schema generation, and environment variable expansion".to_string(),
            category: CrateCategory::Core,
            features: vec![
                FeatureInfo {
                    name: "url2".to_string(),
                    description: "URL type support in configs".to_string(),
                    default: true,
                },
            ],
            dependencies: vec!["serde".to_string(), "schemars".to_string()],
            usage_example: Some(r#"use apollo_configuration::{configuration, parse_yaml};

#[configuration]
struct ServerConfig {
    #[config(default = 8080)]
    port: u16,
    #[config(required)]
    database_url: String,
}"#.to_string()),
        },
        CrateInfo {
            name: "apollo-redaction".to_string(),
            description: "Sensitive data protection preventing accidental logging or serialization".to_string(),
            category: CrateCategory::Core,
            features: vec![
                FeatureInfo {
                    name: "schemars".to_string(),
                    description: "JSON schema support for redacted types".to_string(),
                    default: false,
                },
            ],
            dependencies: vec!["serde".to_string()],
            usage_example: None,
        },
        CrateInfo {
            name: "apollo-observability".to_string(),
            description: "OpenTelemetry integration for distributed tracing, metrics, and structured logging".to_string(),
            category: CrateCategory::Observability,
            features: vec![],
            dependencies: vec!["opentelemetry".to_string(), "tracing".to_string(), "tracing-opentelemetry".to_string()],
            usage_example: None,
        },
        CrateInfo {
            name: "apollo-compression".to_string(),
            description: "Request/response compression middleware supporting Gzip, Brotli, and Deflate".to_string(),
            category: CrateCategory::Middleware,
            features: vec![],
            dependencies: vec!["flate2".to_string(), "brotli".to_string(), "tower".to_string()],
            usage_example: None,
        },
        CrateInfo {
            name: "apollo-cors".to_string(),
            description: "Cross-Origin Resource Sharing (CORS) middleware with origin validation".to_string(),
            category: CrateCategory::Middleware,
            features: vec![],
            dependencies: vec!["tower".to_string()],
            usage_example: None,
        },
        CrateInfo {
            name: "apollo-authentication".to_string(),
            description: "JWT validation, JWKS support, and authentication middleware".to_string(),
            category: CrateCategory::Middleware,
            features: vec![],
            dependencies: vec!["jsonwebtoken".to_string()],
            usage_example: None,
        },
        CrateInfo {
            name: "apollo-qos".to_string(),
            description: "Quality of Service layers: timeouts, retries, rate limiting, concurrency control".to_string(),
            category: CrateCategory::Middleware,
            features: vec![],
            dependencies: vec!["tower".to_string()],
            usage_example: None,
        },
        CrateInfo {
            name: "apollo-json".to_string(),
            description: "High-performance JSON handling with optional SIMD acceleration".to_string(),
            category: CrateCategory::Core,
            features: vec![
                FeatureInfo {
                    name: "simd".to_string(),
                    description: "Enable SIMD-accelerated JSON parsing".to_string(),
                    default: false,
                },
            ],
            dependencies: vec!["serde_json".to_string()],
            usage_example: None,
        },
        CrateInfo {
            name: "apollo-cache".to_string(),
            description: "Cache trait abstraction with async interface and TTL support".to_string(),
            category: CrateCategory::Caching,
            features: vec![],
            dependencies: vec!["async-trait".to_string()],
            usage_example: None,
        },
        CrateInfo {
            name: "apollo-cache-memory".to_string(),
            description: "In-memory LRU cache implementation".to_string(),
            category: CrateCategory::Caching,
            features: vec![],
            dependencies: vec!["apollo-cache".to_string(), "lru".to_string()],
            usage_example: None,
        },
        CrateInfo {
            name: "apollo-cache-redis".to_string(),
            description: "Redis-backed distributed cache implementation".to_string(),
            category: CrateCategory::Caching,
            features: vec![],
            dependencies: vec!["apollo-cache".to_string(), "redis".to_string()],
            usage_example: None,
        },
        CrateInfo {
            name: "apollo-clients".to_string(),
            description: "Unified client abstractions for HTTP, Redis, SQL, gRPC, WebSockets, and more".to_string(),
            category: CrateCategory::Clients,
            features: vec![
                FeatureInfo { name: "full".to_string(), description: "Enable all client types".to_string(), default: false },
                FeatureInfo { name: "http".to_string(), description: "HTTP client".to_string(), default: false },
                FeatureInfo { name: "redis".to_string(), description: "Redis client".to_string(), default: false },
                FeatureInfo { name: "sql".to_string(), description: "SQL client (Postgres, MySQL, SQLite)".to_string(), default: false },
                FeatureInfo { name: "grpc".to_string(), description: "gRPC client".to_string(), default: false },
                FeatureInfo { name: "sockets".to_string(), description: "WebSocket client".to_string(), default: false },
                FeatureInfo { name: "mcp".to_string(), description: "MCP client".to_string(), default: false },
                FeatureInfo { name: "jsonrpc".to_string(), description: "JSON-RPC client".to_string(), default: false },
            ],
            dependencies: vec![],
            usage_example: None,
        },
        CrateInfo {
            name: "apollo-wasm".to_string(),
            description: "WASM component model integration with Wasmtime runtime".to_string(),
            category: CrateCategory::Core,
            features: vec![],
            dependencies: vec!["wasmtime".to_string()],
            usage_example: None,
        },
    ]
}

/// Look up a crate by name.
pub(super) fn get_crate(name: &str) -> Option<CrateInfo> {
    all_crates().into_iter().find(|c| c.name == name)
}
