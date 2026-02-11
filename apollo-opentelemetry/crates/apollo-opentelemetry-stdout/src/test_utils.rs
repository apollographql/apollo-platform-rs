//! Shared test utilities.

use crate::writer::SharedWriter;
use std::io::Write;
use std::sync::{Arc, Mutex};

/// A test buffer that collects written bytes.
pub(crate) struct TestBuffer(pub Arc<Mutex<Vec<u8>>>);

impl Write for TestBuffer {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Create a test writer and its backing buffer.
pub(crate) fn create_test_writer() -> (SharedWriter, Arc<Mutex<Vec<u8>>>) {
    let buffer = Arc::new(Mutex::new(Vec::new()));
    let writer = SharedWriter::custom(TestBuffer(buffer.clone()));
    (writer, buffer)
}

/// Get the output from a test buffer, stripping timestamp prefixes for stable assertions.
pub(crate) fn get_output(buffer: &Arc<Mutex<Vec<u8>>>) -> String {
    let raw = String::from_utf8(buffer.lock().unwrap().clone()).unwrap();
    raw.lines()
        .map(|line| {
            // Remove timestamp prefix (first 12 chars like "00:00:00.000") for stable snapshots
            if line.len() > 12 && line.chars().nth(2) == Some(':') {
                &line[12..]
            } else {
                line
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}
