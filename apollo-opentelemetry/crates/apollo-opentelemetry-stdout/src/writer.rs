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

pub(crate) fn stdout_writer() -> SharedWriter {
    SharedWriter::Stdout
}

pub(crate) fn write_line(writer: &SharedWriter, line: &str) {
    writer.write_line(line);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    struct TestBuffer(Arc<Mutex<Vec<u8>>>);

    impl Write for TestBuffer {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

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
        let buffer = Arc::new(Mutex::new(Vec::new()));
        let writer = SharedWriter::custom(TestBuffer(buffer));
        assert_eq!(format!("{:?}", writer), "SharedWriter::Custom(..)");
    }

    #[test]
    fn test_write_line_custom() {
        let buffer = Arc::new(Mutex::new(Vec::new()));
        let writer = SharedWriter::custom(TestBuffer(buffer.clone()));
        writer.write_line("hello");
        let output = String::from_utf8(buffer.lock().unwrap().clone()).unwrap();
        assert_eq!(output, "hello\n");
    }

    #[test]
    fn test_write_fmt_custom() {
        let buffer = Arc::new(Mutex::new(Vec::new()));
        let writer = SharedWriter::custom(TestBuffer(buffer.clone()));
        writer.write_fmt(format_args!("value: {}", 42));
        let output = String::from_utf8(buffer.lock().unwrap().clone()).unwrap();
        assert_eq!(output, "value: 42");
    }

    #[test]
    fn test_write_line_stdout() {
        // Just verify it doesn't panic - output goes to actual stdout
        let writer = SharedWriter::Stdout;
        writer.write_line("test stdout");
    }

    #[test]
    fn test_write_line_stderr() {
        // Just verify it doesn't panic - output goes to actual stderr
        let writer = SharedWriter::Stderr;
        writer.write_line("test stderr");
    }

    #[test]
    fn test_write_fmt_stdout() {
        let writer = SharedWriter::Stdout;
        writer.write_fmt(format_args!("fmt stdout"));
    }

    #[test]
    fn test_write_fmt_stderr() {
        let writer = SharedWriter::Stderr;
        writer.write_fmt(format_args!("fmt stderr"));
    }

    #[test]
    fn test_stdout_writer_helper() {
        let writer = stdout_writer();
        assert!(matches!(writer, SharedWriter::Stdout));
    }

    #[test]
    fn test_write_line_helper() {
        let buffer = Arc::new(Mutex::new(Vec::new()));
        let writer = SharedWriter::custom(TestBuffer(buffer.clone()));
        write_line(&writer, "via helper");
        let output = String::from_utf8(buffer.lock().unwrap().clone()).unwrap();
        assert_eq!(output, "via helper\n");
    }
}
