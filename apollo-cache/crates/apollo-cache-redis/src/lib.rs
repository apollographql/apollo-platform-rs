//! Redis-backed cache tower layer for Apollo platform services.

mod cache;

pub use cache::{Cache, Error};
