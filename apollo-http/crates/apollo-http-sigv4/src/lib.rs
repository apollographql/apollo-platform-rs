//! AWS SigV4 request signing for the Apollo platform.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod config;
mod credentials;
mod signing;

pub use config::{
    AssumeRoleCredentials, Credentials, DefaultChainCredentials, HardcodedCredentials, SigV4Config,
};
pub use signing::{SigV4SigningError, SigV4SigningLayer, SigV4SigningService};
