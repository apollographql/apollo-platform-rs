use std::error::Error;
use std::fmt;

/// Error returned by [`BlockingServiceAdapter`](crate::BlockingServiceAdapter).
///
/// Wraps the inner [`BlockingService`](crate::BlockingService) error type and adds a variant for
/// the case where the blocking task panicked. The panic is caught by the tokio runtime — it is
/// not propagated to the async caller — and surfaced as [`BlockingError::Panicked`] so callers
/// can match on it explicitly.
#[derive(Debug)]
pub enum BlockingError<E> {
    /// The blocking task returned an error.
    Inner(E),
    /// The blocking task panicked or was aborted by the runtime.
    Panicked,
}

impl<E: fmt::Display> fmt::Display for BlockingError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Inner(e) => fmt::Display::fmt(e, f),
            Self::Panicked => f.write_str("blocking task panicked"),
        }
    }
}

impl<E> Error for BlockingError<E>
where
    E: Error + 'static,
{
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Inner(e) => Some(e),
            Self::Panicked => None,
        }
    }
}

impl<E> From<E> for BlockingError<E> {
    fn from(e: E) -> Self {
        Self::Inner(e)
    }
}
