//! Redis-backed cache tower layer for Apollo platform services.

mod cache;
pub mod key_extractors;

pub use cache::{Cache, Error};
