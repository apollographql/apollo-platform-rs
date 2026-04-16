//! Unified client interface for Apollo platform.
//!
//! This crate re-exports all Apollo client implementations:
//! - HTTP client for REST APIs
//! - Redis client for cache and pub/sub
//! - SQL client for database queries
//! - MCP client for Model Context Protocol
//! - JSON-RPC client
//! - gRPC client
//! - WebSocket/SSE client for streaming
//!
//! ## Feature Flags
//!
//! Enable only the clients you need:
//! - `http` - HTTP/REST client
//! - `redis` - Redis client
//! - `sql` - SQL database client
//! - `mcp` - Model Context Protocol client
//! - `jsonrpc` - JSON-RPC client
//! - `grpc` - gRPC client
//! - `sockets` - WebSocket/SSE client
//! - `full` - All clients

#![forbid(unsafe_code)]
#![warn(missing_docs)]

#[cfg(feature = "http")]
pub use apollo_client_http as http;

#[cfg(feature = "redis")]
pub use apollo_redis_client as redis;

#[cfg(feature = "sql")]
pub use apollo_client_sql as sql;

#[cfg(feature = "mcp")]
pub use apollo_client_mcp as mcp;

#[cfg(feature = "jsonrpc")]
pub use apollo_client_jsonrpc as jsonrpc;

#[cfg(feature = "grpc")]
pub use apollo_client_grpc as grpc;

#[cfg(feature = "sockets")]
pub use apollo_client_sockets as sockets;
