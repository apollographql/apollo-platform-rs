//! Runtime-aware logger for test isolation.

use std::collections::BTreeMap;

use log::kv::{Key, Value, VisitSource};

use super::{CapturedLog, get_test_providers};

/// A logger that captures logs to test-specific collectors based on context.
pub struct RuntimeAwareLogger;

impl log::Log for RuntimeAwareLogger {
    fn enabled(&self, _metadata: &log::Metadata) -> bool {
        true
    }

    fn log(&self, record: &log::Record) {
        if let Some(providers) = get_test_providers() {
            // Collect key-value pairs from the record
            let mut visitor = KeyValueCollector::default();
            let _ = record.key_values().visit(&mut visitor);

            let captured = CapturedLog {
                level: record.level(),
                target: record.target().to_string(),
                message: record.args().to_string(),
                module_path: record.module_path().map(String::from),
                file: record.file().map(String::from),
                line: record.line(),
                attributes: visitor.attributes,
            };

            if let Ok(mut logs) = providers.logs.lock() {
                logs.push(captured);
            }
        }
    }

    fn flush(&self) {}
}

/// Visitor that collects key-value pairs into a BTreeMap.
#[derive(Default)]
struct KeyValueCollector {
    attributes: BTreeMap<String, String>,
}

impl<'kvs> VisitSource<'kvs> for KeyValueCollector {
    fn visit_pair(&mut self, key: Key<'kvs>, value: Value<'kvs>) -> Result<(), log::kv::Error> {
        self.attributes.insert(key.to_string(), value.to_string());
        Ok(())
    }
}
