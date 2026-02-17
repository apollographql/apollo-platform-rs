//! MCP (Model Context Protocol) server implementation.
//!
//! This module provides:
//! - Mock MCP servers for testing (calculator, weather)
//! - A gateway that aggregates tools from multiple downstream servers with persistent connections

mod downstream;
mod gateway;
mod mock;
mod session;
mod client;


#[cfg(test)]
mod tests;

pub(crate) use gateway::{GatewayConfig, McpGateway, ServerConfig};
pub(crate) use mock::{CalculatorServer, WeatherServer};
