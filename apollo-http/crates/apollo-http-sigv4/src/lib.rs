//! AWS SigV4 request signing for the Apollo platform.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod config;
mod credentials;

pub use config::{
    AssumeRoleCredentials, Credentials, DefaultChainCredentials, HardcodedCredentials, SigV4Config,
};
