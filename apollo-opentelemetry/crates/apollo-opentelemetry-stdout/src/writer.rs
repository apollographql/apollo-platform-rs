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

    /// Print a line to this writer, this will panic if this fails.
    ///
    /// It is appropriate for this to panic as to fail to write out a line and then continue risks
    /// continuing a process where the logs are not being written or are malformed.
    pub fn print_line(&self, line: &str) {
        match self {
            Self::Stdout => {
                if let Err(e) = writeln!(io::stdout(), "{line}") {
                    panic!("failed to write to out: {}", e);
                }
            }
            Self::Stderr => {
                if let Err(e) = writeln!(io::stderr(), "{line}") {
                    panic!("failed to write to stderr: {}", e);
                }
            }
            Self::Custom(writer) => {
                if let Ok(mut guard) = writer.lock()
                    && let Err(e) = writeln!(guard, "{line}")
                {
                    panic!("failed to write to custom writer: {}", e);
                }
            }
        }
    }
}

pub(crate) fn stdout_writer() -> SharedWriter {
    SharedWriter::Stdout
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_utils::create_test_writer;

    #[test]
    fn test_debug_stdout() {
        let writer = SharedWriter::Stdout;
        assert_eq!(format!("{:?}", writer), "SharedWriter::Stdout");
    }

    #[test]
    fn test_debug_stderr() {
        let writer = SharedWriter::Stderr;
        assert_eq!(format!("{:?}", writer), "SharedWriter::Stderr");
    }

    #[test]
    fn test_debug_custom() {
        let (writer, _) = create_test_writer();
        assert_eq!(format!("{:?}", writer), "SharedWriter::Custom(..)");
    }

    #[test]
    fn test_write_line_custom() {
        let (writer, buffer) = create_test_writer();
        writer.print_line("hello");
        let output = String::from_utf8(buffer.lock().unwrap().clone()).unwrap();
        assert_eq!(output, "hello\n");
    }

    #[test]
    fn test_write_line_stdout() {
        // Just verify it doesn't panic - output goes to actual stdout
        let writer = SharedWriter::Stdout;
        writer.print_line("test stdout");
    }

    #[test]
    fn test_write_line_stderr() {
        // Just verify it doesn't panic - output goes to actual stderr
        let writer = SharedWriter::Stderr;
        writer.print_line("test stderr");
    }

    #[test]
    fn test_stdout_writer_helper() {
        let writer = stdout_writer();
        assert!(matches!(writer, SharedWriter::Stdout));
    }
}
