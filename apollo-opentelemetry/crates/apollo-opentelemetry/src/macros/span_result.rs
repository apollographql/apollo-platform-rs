//! Autoref specialization types for setting span status based on result type.

use std::fmt::Display;

use opentelemetry::trace::{Status, TraceContextExt as _};

/// Wrapper for autoref specialization in `span_result!` macro.
pub struct SpanResultRef<'a, T>(pub &'a T);

/// Trait for recording span status based on result type.
///
/// Uses autoref specialization: the macro calls `record` on `&&&&SpanResultRef`, so the impl
/// needing the fewest auto-derefs wins. In priority order: `Result` with a `Display` error,
/// any other `Result`, then any other type.
pub trait RecordSpanResult {
    fn record(&self);
}

fn set_status(status: Status) {
    opentelemetry::Context::current().span().set_status(status);
}

// Highest priority: the error's message becomes the status description.
impl<T, E: Display> RecordSpanResult for &&&SpanResultRef<'_, Result<T, E>> {
    fn record(&self) {
        match self.0 {
            Ok(_) => set_status(Status::Ok),
            Err(e) => set_status(Status::error(e.to_string())),
        }
    }
}

// An error without `Display` has no message to report. Its type name would not be a message
// either, and `std::any::type_name` output is not stable across compiler versions.
impl<T, E> RecordSpanResult for &&SpanResultRef<'_, Result<T, E>> {
    fn record(&self) {
        match self.0 {
            Ok(_) => set_status(Status::Ok),
            Err(_) => set_status(Status::error("")),
        }
    }
}

// Fallback: non-Result types are a no-op
impl<T> RecordSpanResult for &SpanResultRef<'_, T> {
    fn record(&self) {}
}

/// Internal macro for setting span status. Not part of the public API.
#[doc(hidden)]
#[macro_export]
macro_rules! span_result {
    ($expr:expr) => {{
        use $crate::__private::RecordSpanResult as _;
        (&&&&$crate::__private::SpanResultRef(&$expr)).record();
    }};
}
