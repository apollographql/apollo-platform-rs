//! Borrowing one specific error out of the chain it arrived in.

use miette::Diagnostic;
use std::error::Error;
use std::sync::Arc;

/// Borrow the first error of type `E` in `error` or anything it wraps.
///
/// Use it to act on one specific failure — rendering your own response for it, retrying it,
/// counting it — and pass everything else along untouched. Dereference a boxed error to pass it
/// in, as below.
///
/// # Example
///
/// ```rust
/// use apollo_errors::{find_in, Error};
/// use miette::Diagnostic;
///
/// #[derive(Debug, Error, Diagnostic)]
/// #[error("too many requests")]
/// #[diagnostic(code(example::rate_limited))]
/// struct RateLimited {
///     retry_after: u64,
/// }
///
/// let rejection: Box<dyn std::error::Error + Send + Sync> =
///     Box::new(RateLimited { retry_after: 30 });
/// assert_eq!(
///     find_in::<RateLimited>(&*rejection).map(|limited| limited.retry_after),
///     Some(30),
/// );
///
/// let unrelated: Box<dyn std::error::Error + Send + Sync> = "the host is unreachable".into();
/// assert!(find_in::<RateLimited>(&*unrelated).is_none());
/// ```
pub fn find_in<'a, E: Error + 'static>(error: &'a (dyn Error + 'static)) -> Option<&'a E> {
    std::iter::successors(Some(error), |error| next(*error)).find_map(here::<E>)
}

/// The error at this point in the chain, if it is an `E`, whether held directly or behind a
/// `Box<E>` or an `Arc<E>`.
fn here<'a, E: Error + 'static>(error: &'a (dyn Error + 'static)) -> Option<&'a E> {
    error
        .downcast_ref::<E>()
        .or_else(|| error.downcast_ref::<Box<E>>().map(|held| &**held))
        .or_else(|| error.downcast_ref::<Arc<E>>().map(|shared| &**shared))
}

/// The next error in the chain.
///
/// An error held behind a trait object — shared as an `Arc`, or boxed as the `Box<dyn Diagnostic>`
/// this workspace passes diagnostics around in — reports the source of the error it holds as its
/// own source, so step into the wrapper rather than asking it for a source and skipping past what
/// it holds.
fn next<'a>(error: &'a (dyn Error + 'static)) -> Option<&'a (dyn Error + 'static)> {
    macro_rules! step_into {
        ($($wrapper:ty),*) => {
            $(
                if let Some(wrapper) = error.downcast_ref::<$wrapper>() {
                    return Some(&**wrapper);
                }
            )*
        };
    }

    step_into!(
        Arc<dyn Error + Send + Sync>,
        Arc<dyn Error + Send>,
        Arc<dyn Error>,
        Box<dyn Diagnostic + Send + Sync>,
        Box<dyn Diagnostic + Send>,
        Box<dyn Diagnostic>,
        Arc<dyn Diagnostic + Send + Sync>,
        Arc<dyn Diagnostic + Send>,
        Arc<dyn Diagnostic>
    );

    error.source()
}
