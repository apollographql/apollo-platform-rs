//! Thread-safe writer abstraction.

use std::fmt;
use std::io::{self, Write};
use std::sync::{Arc, Mutex};

/// A thread-safe writer that can be shared across threads.
///
/// This enum avoids double-locking for stdout/stderr (which already have internal
/// locking) while still supporting custom writers that need mutex protection.
#[derive(Clone)]
pub enum SharedWriter {
    /// Write to stdout using its built-in locking.
    Stdout,
    /// Write to stderr using its built-in locking.
    Stderr,
    /// Write to a custom writer protected by a mutex.
    Custom(Arc<Mutex<dyn Write + Send>>),
}

impl fmt::Debug for SharedWriter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Stdout => f.write_str("SharedWriter::Stdout"),
            Self::Stderr => f.write_str("SharedWriter::Stderr"),
            Self::Custom(_) => f.write_str("SharedWriter::Custom(..)"),
        }
    }
}

impl SharedWriter {
    /// Create a shared writer wrapping a custom `Write` implementation.
    pub fn custom<W: Write + Send + 'static>(writer: W) -> Self {
        Self::Custom(Arc::new(Mutex::new(writer)))
    }

    /// Write a line to this writer, handling errors gracefully.
    pub fn write_line(&self, line: &str) {
        match self {
            Self::Stdout => {
                // Stdout locks internally per-write, no explicit lock needed
                let _ = writeln!(io::stdout(), "{line}");
            }
            Self::Stderr => {
                let _ = writeln!(io::stderr(), "{line}");
            }
            Self::Custom(writer) => {
                if let Ok(mut guard) = writer.lock() {
                    let _ = writeln!(guard, "{line}");
                }
            }
        }
    }

    /// Write formatted content to this writer, handling errors gracefully.
    pub fn write_fmt(&self, args: fmt::Arguments<'_>) {
        match self {
            Self::Stdout => {
                let _ = io::stdout().write_fmt(args);
            }
            Self::Stderr => {
                let _ = io::stderr().write_fmt(args);
            }
            Self::Custom(writer) => {
                if let Ok(mut guard) = writer.lock() {
                    let _ = guard.write_fmt(args);
                }
            }
        }
    }
}

/// Create a shared writer for stdout.
pub(crate) fn stdout_writer() -> SharedWriter {
    SharedWriter::Stdout
}

/// Write a line to the shared writer.
pub(crate) fn write_line(writer: &SharedWriter, line: &str) {
    writer.write_line(line);
}
