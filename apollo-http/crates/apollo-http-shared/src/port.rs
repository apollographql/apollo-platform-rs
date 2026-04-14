/// Returns `None` if `port` is the default for `scheme`, otherwise `Some(port)`.
///
/// Per OTel HTTP semantic conventions, `server.port` is omitted on spans when it
/// equals the scheme default (80 for http, 443 for https).
pub fn suppress_default_port(port: Option<u16>, scheme: &str) -> Option<u16> {
    match (port, scheme) {
        (Some(80), "http") | (Some(443), "https") => None,
        (p, _) => p,
    }
}

#[cfg(test)]
mod tests {
    use super::suppress_default_port;

    #[test]
    fn default_http_port_suppressed() {
        assert_eq!(suppress_default_port(Some(80), "http"), None);
    }

    #[test]
    fn default_https_port_suppressed() {
        assert_eq!(suppress_default_port(Some(443), "https"), None);
    }

    #[test]
    fn non_default_port_retained() {
        assert_eq!(suppress_default_port(Some(8080), "http"), Some(8080));
        assert_eq!(suppress_default_port(Some(8443), "https"), Some(8443));
    }

    #[test]
    fn cross_scheme_default_ports_retained() {
        // Port 443 on plain http and port 80 on https are not defaults.
        assert_eq!(suppress_default_port(Some(443), "http"), Some(443));
        assert_eq!(suppress_default_port(Some(80), "https"), Some(80));
    }

    #[test]
    fn no_port_stays_none() {
        assert_eq!(suppress_default_port(None, "http"), None);
        assert_eq!(suppress_default_port(None, "https"), None);
    }
}
