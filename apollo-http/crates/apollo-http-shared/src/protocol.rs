use std::sync::{Arc, OnceLock};

/// HTTP protocol version string for HTTP/1.1.
pub const HTTP_1_1: &str = "1.1";
/// HTTP protocol version string for HTTP/2.
pub const HTTP_2: &str = "2";

/// Write-once cell for the protocol version used by a single request or connection.
///
/// Construct with an initial (configured) version. Call [`set`](Self::set) once the actual
/// negotiated version is known (e.g. after ALPN). [`get`](Self::get) returns the negotiated
/// version, falling back to the configured version if [`set`](Self::set) has not been called.
///
/// Cheap to clone: all clones share the same underlying value.
#[derive(Clone, Debug)]
pub struct ProtocolVersionCell {
    configured: &'static str,
    actual: Arc<OnceLock<&'static str>>,
}

impl ProtocolVersionCell {
    /// Creates a new `ProtocolVersionCell` with the given initial version.
    pub fn new(configured: &'static str) -> Self {
        Self {
            configured,
            actual: Arc::new(OnceLock::new()),
        }
    }

    /// Sets the actual negotiated version. Only the first call takes effect.
    pub fn set(&self, version: &'static str) {
        self.actual
            .set(version)
            .expect("protocol must only be set once");
    }

    /// Returns the actual version set via [`set`](Self::set), or the configured version if not yet set.
    pub fn get(&self) -> &'static str {
        self.actual.get().copied().unwrap_or(self.configured)
    }
}

#[cfg(test)]
mod tests {
    use super::{HTTP_1_1, HTTP_2, ProtocolVersionCell};

    #[test]
    fn get_before_set_returns_configured() {
        let v = ProtocolVersionCell::new(HTTP_1_1);
        assert_eq!(v.get(), HTTP_1_1);
    }

    #[test]
    fn get_after_set_returns_actual() {
        let v = ProtocolVersionCell::new(HTTP_1_1);
        v.set(HTTP_2);
        assert_eq!(v.get(), HTTP_2);
    }

    #[test]
    #[should_panic(expected = "protocol must only be set once")]
    fn can_only_be_set_once() {
        let v = ProtocolVersionCell::new(HTTP_1_1);
        v.set(HTTP_2);
        v.set(HTTP_1_1); // second set is ignored
        assert_eq!(v.get(), HTTP_2);
    }

    #[test]
    fn clones_share_the_same_value() {
        let v1 = ProtocolVersionCell::new(HTTP_1_1);
        let v2 = v1.clone();
        v1.set(HTTP_2);
        assert_eq!(v2.get(), HTTP_2);
    }
}
