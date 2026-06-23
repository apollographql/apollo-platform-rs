//! AWS SigV4 request signing for the Apollo platform.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod config;
#[allow(dead_code, unused_imports)]
mod credentials;
mod signing;

pub use config::{
    AssumeRoleCredentials, Credentials, DefaultChainCredentials, HardcodedCredentials, SigV4Config,
};
pub use signing::{
    DEFAULT_BUFFERED_THRESHOLD, DEFAULT_CHUNK_SIZE, MIN_CHUNK_SIZE, SigV4SigningError,
    SigV4SigningLayer, SigV4SigningService,
};
