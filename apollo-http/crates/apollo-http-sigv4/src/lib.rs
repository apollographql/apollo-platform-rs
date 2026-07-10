//! AWS SigV4 request signing for the Apollo platform.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod byte_size;
mod config;
#[allow(dead_code, unused_imports)]
mod credentials;
mod signing;

pub use config::{
    AssumeRoleCredentials, BodySigning, ChunkedSigningConfig, Credentials, DefaultChainCredentials,
    HardcodedCredentials, SigV4Config,
};
pub use signing::{SigV4SigningError, SigV4SigningLayer, SigV4SigningService};
