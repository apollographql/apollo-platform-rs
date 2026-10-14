//! MCP (Model Context Protocol) server implementation.
//!
//! This module provides:
//! - Mock MCP servers for testing (calculator, weather)
//! - A gateway that aggregates tools from multiple downstream servers with persistent connections

mod client;
mod downstream;
mod gateway;
mod mock;
mod session;
mod store_context;

#[cfg(test)]
mod tests;

pub(crate) use client::TowerHttpClient;
pub(crate) use gateway::{DownstreamServerConfig, GatewayConfig, McpGateway};
pub(crate) use mock::{CalculatorServer, WeatherServer};
pub(crate) use store_context::{StoreContextLayer, StoredContext};
