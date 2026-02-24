//! A synchronous log processor that avoids nested executor issues.
//!
//! The standard `SimpleLogProcessor` uses `futures_executor::block_on()` to run
//! async exporters synchronously. This causes panics when used with libraries
//! that also use `block_on()` (like wiremock) because `futures_executor` doesn't
//! allow nested `block_on()` calls.
//!
//! This processor avoids the issue by polling the future directly with a noop
//! waker. This works for exporters like `InMemoryLogExporter` and `StdoutLogExporter`
//! that don't actually yield - they're synchronous internally despite having an
//! async signature.

use std::fmt::Debug;
use std::pin::pin;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::{Context, Poll};

use futures::task::noop_waker;
use opentelemetry::InstrumentationScope;
use opentelemetry_sdk::error::OTelSdkResult;
use opentelemetry_sdk::logs::{LogBatch, LogExporter, LogProcessor, SdkLogRecord};

/// A log processor that exports logs synchronously without using `block_on()`.
///
/// This polls the exporter's future directly with a noop waker, which works for
/// exporters that complete synchronously (like `InMemoryLogExporter`).
///
/// # Panics
///
/// Panics if the exporter's `export()` method returns `Poll::Pending`.
pub(crate) struct SyncLogProcessor<E: LogExporter> {
    exporter: Mutex<E>,
    is_shutdown: AtomicBool,
}

impl<E: LogExporter> Debug for SyncLogProcessor<E> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SyncLogProcessor")
            .field("is_shutdown", &self.is_shutdown)
            .finish()
    }
}

impl<E: LogExporter> SyncLogProcessor<E> {
    /// Create a new sync log processor with the given exporter.
    pub(crate) fn new(exporter: E) -> Self {
        Self {
            exporter: Mutex::new(exporter),
            is_shutdown: AtomicBool::new(false),
        }
    }
}

impl<E: LogExporter> LogProcessor for SyncLogProcessor<E> {
    fn emit(&self, record: &mut SdkLogRecord, instrumentation: &InstrumentationScope) {
        if self.is_shutdown.load(Ordering::Relaxed) {
            return;
        }

        let Ok(exporter) = self.exporter.lock() else {
            return;
        };

        let log_tuple = &[(record as &SdkLogRecord, instrumentation)];
        let batch = LogBatch::new(log_tuple);

        let mut future = pin!(exporter.export(batch));
        let waker = noop_waker();
        let mut cx = Context::from_waker(&waker);

        match future.as_mut().poll(&mut cx) {
            Poll::Ready(Ok(())) => {}
            Poll::Ready(Err(e)) => {
                unreachable!("exporter returned error: {}", e);
            }
            Poll::Pending => {
                unreachable!(
                    "SyncLogProcessor can only be used with exporters that complete synchronously."
                );
            }
        }
    }

    fn force_flush(&self) -> OTelSdkResult {
        Ok(())
    }

    fn shutdown(&self) -> OTelSdkResult {
        self.is_shutdown.store(true, Ordering::Relaxed);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use opentelemetry_sdk::logs::InMemoryLogExporter;

    // Low quality tests for coverage.
    #[test]
    fn debug_format() {
        let exporter = InMemoryLogExporter::default();
        let processor = SyncLogProcessor::new(exporter);

        let debug = format!("{:?}", processor);
        assert!(debug.contains("SyncLogProcessor"));
        assert!(debug.contains("is_shutdown"));
    }

    #[test]
    fn force_flush_succeeds() {
        let exporter = InMemoryLogExporter::default();
        let processor = SyncLogProcessor::new(exporter);

        assert!(processor.force_flush().is_ok());
    }
}
