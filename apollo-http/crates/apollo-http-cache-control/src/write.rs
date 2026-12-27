use std::time::Duration;
use std::time::Instant;

use http::HeaderMap;
use http::HeaderValue;
use http::header::AGE;
use http::header::CACHE_CONTROL;

use crate::CacheControl;

impl CacheControl {
    /// Writes this value to `headers` as the `Cache-Control` of a response sent at `now`.
    ///
    /// Replaces every `Cache-Control` line with one, and removes `Age`, because `max-age` and
    /// `s-maxage` are written as the whole seconds left at `now`. A `no-store` value is written as
    /// `no-store` alone, and a value with no directives removes `Cache-Control`.
    ///
    /// # Example
    ///
    /// ```
    /// use std::time::{Duration, Instant};
    ///
    /// use apollo_http_cache_control::CacheControl;
    /// use http::HeaderMap;
    /// use http::header::{AGE, CACHE_CONTROL};
    ///
    /// let received_at = Instant::now();
    /// let mut headers = HeaderMap::new();
    /// headers.insert(CACHE_CONTROL, "public, max-age=300".parse()?);
    /// headers.insert(AGE, "100".parse()?);
    /// let value = CacheControl::from_headers(&headers, received_at).expect("header present");
    ///
    /// let mut response = HeaderMap::new();
    /// value.write_headers(&mut response, received_at + Duration::from_secs(50));
    /// assert_eq!(response[CACHE_CONTROL], "max-age=150, public");
    /// assert!(!response.contains_key(AGE));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn write_headers(&self, headers: &mut HeaderMap, now: Instant) {
        headers.remove(AGE);
        let directives = self.directives(now);
        if directives.is_empty() {
            headers.remove(CACHE_CONTROL);
        } else {
            let value = HeaderValue::try_from(directives.join(", "))
                .expect("Cache-Control directives are visible ASCII");
            headers.insert(CACHE_CONTROL, value);
        }
    }

    fn directives(&self, now: Instant) -> Vec<String> {
        if self.no_store {
            return vec!["no-store".to_owned()];
        }
        let seconds = |name: &str, value: Option<Duration>| {
            value.map(|value| format!("{name}={}", value.as_secs()))
        };
        let flag = |name: &str, set: bool| set.then(|| name.to_owned());
        [
            seconds("max-age", self.max_age(now)),
            seconds("s-maxage", self.s_maxage(now)),
            flag("public", self.public),
            flag("private", self.private),
            flag("no-cache", self.no_cache),
            flag("must-revalidate", self.must_revalidate),
            flag("proxy-revalidate", self.proxy_revalidate),
            flag("no-transform", self.no_transform),
            flag("must-understand", self.must_understand),
            flag("immutable", self.immutable),
            seconds("stale-while-revalidate", self.stale_while_revalidate),
            seconds("stale-if-error", self.stale_if_error),
        ]
        .into_iter()
        .flatten()
        .collect()
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;
    use std::time::Instant;

    use http::HeaderMap;
    use http::header::AGE;
    use http::header::CACHE_CONTROL;

    use crate::CacheControl;

    fn parse_at(received_at: Instant, header: &str) -> CacheControl {
        let mut headers = HeaderMap::new();
        headers.insert(CACHE_CONTROL, header.parse().unwrap());
        CacheControl::from_headers(&headers, received_at).unwrap()
    }

    fn written(value: &CacheControl, now: Instant) -> Option<String> {
        let mut headers = HeaderMap::new();
        value.write_headers(&mut headers, now);
        headers
            .get(CACHE_CONTROL)
            .map(|value| value.to_str().unwrap().to_owned())
    }

    #[test]
    fn writes_every_directive_in_a_fixed_order() {
        let now = Instant::now();
        let value = parse_at(
            now,
            "Stale-If-Error=5, immutable, must-understand, no-transform, proxy-revalidate, \
             must-revalidate, no-cache, private, s-maxage=20, stale-while-revalidate=10, \
             max-age=30, x-extension",
        );
        assert_eq!(
            written(&value, now).unwrap(),
            "max-age=30, s-maxage=20, private, no-cache, must-revalidate, proxy-revalidate, \
             no-transform, must-understand, immutable, stale-while-revalidate=10, \
             stale-if-error=5"
        );
    }

    #[test]
    fn no_store_is_written_alone() {
        assert_eq!(
            written(&CacheControl::NO_STORE, Instant::now()).unwrap(),
            "no-store"
        );
    }

    #[test]
    fn lifetimes_are_written_as_the_whole_seconds_left() {
        let received_at = Instant::now();
        let value = parse_at(received_at, "public, max-age=60, s-maxage=90");
        let now = received_at + Duration::from_millis(30_500);
        assert_eq!(
            written(&value, now).unwrap(),
            "max-age=29, s-maxage=59, public"
        );
        let much_later = received_at + Duration::from_secs(600);
        assert_eq!(
            written(&value, much_later).unwrap(),
            "max-age=0, s-maxage=0, public"
        );
    }

    #[test]
    fn replaces_existing_lines_and_removes_age() {
        let now = Instant::now();
        let mut headers = HeaderMap::new();
        headers.append(CACHE_CONTROL, "public".parse().unwrap());
        headers.append(CACHE_CONTROL, "max-age=600".parse().unwrap());
        headers.insert(AGE, "10".parse().unwrap());

        parse_at(now, "private, max-age=5").write_headers(&mut headers, now);

        let lines: Vec<_> = headers.get_all(CACHE_CONTROL).iter().collect();
        assert_eq!(lines, ["max-age=5, private"]);
        assert!(!headers.contains_key(AGE));
    }

    #[test]
    fn a_value_with_no_directives_removes_the_header() {
        let now = Instant::now();
        let mut headers = HeaderMap::new();
        headers.insert(CACHE_CONTROL, "public".parse().unwrap());
        CacheControl::default().write_headers(&mut headers, now);
        assert!(!headers.contains_key(CACHE_CONTROL));
    }

    #[test]
    fn a_written_value_reads_back_the_same() {
        let now = Instant::now();
        let value = parse_at(now, "s-maxage=20, no-cache, max-age=30, stale-if-error=5");
        assert_eq!(parse_at(now, &written(&value, now).unwrap()), value);
    }
}
