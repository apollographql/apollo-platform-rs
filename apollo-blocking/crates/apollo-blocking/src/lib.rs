//! Tower service for dispatching CPU-bound work to the tokio blocking thread pool with
//! cooperative cancellation.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod service;

pub use service::BlockingService;
pub use tokio_util::sync::CancellationToken;
