//! Tower service for dispatching CPU-bound work to the tokio blocking thread pool with
//! cooperative cancellation.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod adapter;
mod builder;
mod error;
mod instruments;
mod service;

pub use adapter::{BlockingFuture, BlockingServiceAdapter};
pub use builder::ServiceBuilderExt;
pub use error::BlockingError;
pub use service::BlockingService;
pub use tokio_util::sync::CancellationToken;
