//! Cross-Origin Resource Sharing (CORS) for Apollo platform.
//!
//! Browsers enforce a Same-Origin Policy. Without CORS, a browser at
//! `https://app.example.com` cannot call an API at `https://api.example.com`.
//! A more in-depth explanation is available [on MDN](https://developer.mozilla.org/en-US/docs/Web/HTTP/Guides/CORS).
//!
//! See [CorsLayer] for documentation on when and how to use CORS.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod config;
mod layer;
mod types;

pub use apollo_configuration::types::HeaderName;
pub use apollo_configuration::types::Method;
pub use config::CorsConfig;
pub use config::PolicyConfig;
pub use config::PrivateNetworkAccessPolicyConfig;
pub use layer::CorsLayer;
pub use layer::CorsService;
pub use types::ListOrAny;
pub use types::Origin;
