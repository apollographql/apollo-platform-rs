//! Autoref specialization types for setting span status based on result type.

use std::fmt::Display;

/// Wrapper for autoref specialization in `span_result!` macro.
pub struct SpanResultRef<'a, T>(pub &'a T);

/// Trait for recording span status based on result type.
/// Uses autoref specialization: `&&SpanResultRef<Result<T, E>>` takes priority over `&SpanResultRef<T>`.
pub trait RecordSpanResult {
    fn record(&self);
}

// High priority: Result types set span status
impl<T, E: Display> RecordSpanResult for &&SpanResultRef<'_, Result<T, E>> {
    fn record(&self) {
        use opentelemetry::trace::{Status, TraceContextExt as _};
        match self.0 {
            Ok(_) => {
                opentelemetry::Context::current()
                    .span()
                    .set_status(Status::Ok);
            }
            Err(e) => {
                opentelemetry::Context::current()
                    .span()
                    .set_status(Status::error(e.to_string()));
            }
        }
    }
}

// Fallback: non-Result types are a no-op
impl<T> RecordSpanResult for &SpanResultRef<'_, T> {
    fn record(&self) {}
}

/// Sets the current span status based on a value's type.
///
/// - `Result::Ok(_)` → sets span status to `Ok`
/// - `Result::Err(e)` → sets span status to `Error` with the error message
/// - Non-`Result` types → no-op (span status unchanged)
///
/// Closure and async block forms of [`span!`] call this automatically. Use this
/// macro directly when you need explicit control over when status is set:
///
/// ```
/// use apollo_opentelemetry::{span, span_result};
///
/// # fn do_step_one() -> Result<(), String> { Ok(()) }
/// fn process() -> Result<(), String> {
///     span!("process", || {
///         let result = do_step_one();
///         span_result!(result);
///         // Do some other processing
///         result
///     })
/// }
/// ```
///
/// [`span!`]: crate::span
#[macro_export]
macro_rules! span_result {
    ($expr:expr) => {{
        use $crate::__private::RecordSpanResult as _;
        (&&&$crate::__private::SpanResultRef(&$expr)).record();
    }};
}
