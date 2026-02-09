//! Thread-safe writer abstraction.

use std::io::{self, Write};
use std::sync::{Arc, Mutex};

/// A writer that can be shared across threads.
pub type SharedWriter = Arc<Mutex<dyn Write + Send>>;

/// Create a shared writer for stdout.
pub(crate) fn stdout_writer() -> SharedWriter {
    Arc::new(Mutex::new(io::stdout()))
}

/// Write a line to the shared writer, handling lock poisoning gracefully.
pub(crate) fn write_line(writer: &SharedWriter, line: &str) {
    if let Ok(mut guard) = writer.lock() {
        let _ = writeln!(guard, "{line}");
    }
}
