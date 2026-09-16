use http::Version;
use std::sync::{Arc, OnceLock};

/// Returns the OTel `network.protocol.version` string for an HTTP version.
pub fn version_str(version: Version) -> &'static str {
    match version {
        Version::HTTP_09 => "0.9",
        Version::HTTP_10 => "1.0",
        Version::HTTP_11 => "1.1",
        Version::HTTP_2 => "2",
        Version::HTTP_3 => "3",
        _ => unreachable!("unknown HTTP version: {version:?}"),
    }
}

/// Write-once cell for the protocol version used by a single request or connection.
///
/// Construct with an initial (configured) version. Call [`set`](Self::set) once the actual
/// negotiated version is known (e.g. after ALPN). [`get`](Self::get) returns the negotiated
/// version, falling back to the configured version if [`set`](Self::set) has not been called.
///
/// Cheap to clone: all clones share the same underlying value.
#[derive(Clone, Debug)]
pub struct ProtocolVersionCell {
    configured: Version,
    actual: Arc<OnceLock<Version>>,
}

impl ProtocolVersionCell {
    /// Creates a new `ProtocolVersionCell` with the given initial version.
    pub fn new(configured: Version) -> Self {
        Self {
            configured,
            actual: Arc::new(OnceLock::new()),
        }
    }

    /// Sets the actual negotiated version. Only the first call takes effect.
    pub fn set(&self, version: Version) {
        self.actual
            .set(version)
            .expect("protocol must only be set once");
    }

    /// Returns the actual version set via [`set`](Self::set), or the configured version if not yet set.
    pub fn get(&self) -> Version {
        self.actual.get().copied().unwrap_or(self.configured)
    }
}

#[cfg(test)]
mod tests {
    use http::Version;

    use super::ProtocolVersionCell;

    #[test]
    fn get_before_set_returns_configured() {
        let v = ProtocolVersionCell::new(Version::HTTP_11);
        assert_eq!(v.get(), Version::HTTP_11);
    }

    #[test]
    fn get_after_set_returns_actual() {
        let v = ProtocolVersionCell::new(Version::HTTP_11);
        v.set(Version::HTTP_2);
        assert_eq!(v.get(), Version::HTTP_2);
    }

    #[test]
    #[should_panic(expected = "protocol must only be set once")]
    fn can_only_be_set_once() {
        let v = ProtocolVersionCell::new(Version::HTTP_11);
        v.set(Version::HTTP_2);
        v.set(Version::HTTP_11); // second set is ignored
        assert_eq!(v.get(), Version::HTTP_2);
    }

    #[test]
    fn clones_share_the_same_value() {
        let v1 = ProtocolVersionCell::new(Version::HTTP_11);
        let v2 = v1.clone();
        v1.set(Version::HTTP_2);
        assert_eq!(v2.get(), Version::HTTP_2);
    }
}
