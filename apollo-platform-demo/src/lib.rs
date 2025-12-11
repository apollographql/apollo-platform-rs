//! Apollo Platform Demo - MCP server for crate discovery.
//!
//! This crate demonstrates how to build an MCP (Model Context Protocol) server using the Apollo
//! platform libraries. It serves as a reference implementation showing:
//!
//! - **Configuration**: Using `apollo-configuration` for type-safe, validated config with defaults
//! - **Error handling**: Using `apollo-errors` for structured errors with content negotiation
//! - **HTTP server**: Using axum with tower middleware for observability and rate limiting
//! - **MCP protocol**: Implementing an MCP server with the `rmcp` crate
//!
//! # Crate Structure
//!
//! The library exposes only the MCP server implementation. The binary (in `main.rs`) handles CLI,
//! configuration loading, and HTTP server setup. This separation allows the MCP server logic to
//! be tested independently and potentially reused in other contexts.

mod mcp;

pub use mcp::ApolloPlatformServer;
