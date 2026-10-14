//! Real Redis and Valkey servers, run as local processes, for testing Redis clients under failure.
//!
//! Start a topology, point the client under test at it, then break it through [`Server`]:
//! freeze, kill and restart nodes or pause clients, and read server-side counters to see how the
//! client reacted. Every process is killed when its topology is dropped, and also when the test
//! process dies, including by `SIGKILL`.
//!
//! The server binary comes from `APOLLO_REDIS_TEST_SERVER` (a path to `redis-server` or
//! `valkey-server`), otherwise from `redis-server` or `valkey-server` on `PATH`. In
//! apollo-platform-rs, `just redis-test-servers` installs the pinned versions CI uses, so a
//! failing test reproduces locally with:
//!
//! ```sh
//! APOLLO_REDIS_TEST_SERVER="$(just valkey-server)" cargo test -p <crate> <test>
//! ```
//!
//! # Example
//!
//! ```no_run
//! use std::time::Duration;
//!
//! use apollo_redis_test::Standalone;
//!
//! # async fn example() -> Result<(), apollo_redis_test::Error> {
//! let topology = Standalone::start().await?;
//! let server = topology.server();
//! // Connect the client under test to server.url(), then:
//! server.freeze()?;
//! // ... the client sees a server that accepts connections but never answers ...
//! server.thaw()?;
//! assert!(server.connections_received().await? < 10);
//! # Ok(()) }
//! ```

mod binary;
mod child;
mod error;
mod ports;
mod resp;
mod server;
mod standalone;

pub use error::Error;
pub use server::Server;
pub use standalone::Standalone;
