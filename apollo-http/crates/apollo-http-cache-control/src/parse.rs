use std::time::Duration;
use std::time::Instant;

use http::HeaderMap;
use http::header::AGE;
use http::header::CACHE_CONTROL;

use crate::CacheControl;
use crate::cache_control::Expiry;

/// The largest delta-seconds value kept; larger values are read as this one (RFC 9111 §1.2.2).
const MAX_DELTA_SECONDS: u64 = 1 << 31;

impl CacheControl {
    /// Reads the `Cache-Control` and `Age` headers of a response received at `received_at`.
    ///
    /// Returns `None` when the response has no `Cache-Control` header. Every `Cache-Control`
    /// line is read as one list, following RFC 9111 §5.2:
    ///
    /// - Directive names match in any case, and unknown directives are ignored.
    /// - A repeated directive keeps its strictest value: the smallest `max-age`, `s-maxage`,
    ///   `stale-while-revalidate` and `stale-if-error`.
    /// - `private` and `no-cache` with a field list read as their bare forms.
    /// - `private` with `public` reads as `private`, and `no-store` reads as
    ///   [`CacheControl::NO_STORE`].
    /// - A `max-age`, `s-maxage`, `stale-while-revalidate` or `stale-if-error` with no value or a
    ///   value that is not a number of seconds reads as zero: a bad `max-age` or `s-maxage` makes the
    ///   response already stale (RFC 9111 §4.2.1), and a bad stale window allows no stale use.
    ///
    /// `max-age` and `s-maxage` are counted from `received_at` less the response's `Age`. An
    /// `Age` that is not a number of seconds is ignored.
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
    /// let mut headers = HeaderMap::new();
    /// headers.insert(CACHE_CONTROL, "Private, max-age=60".parse()?);
    /// headers.insert(AGE, "20".parse()?);
    ///
    /// let now = Instant::now();
    /// let value = CacheControl::from_headers(&headers, now).expect("header present");
    /// assert!(value.private());
    /// assert_eq!(value.max_age(now), Some(Duration::from_secs(40)));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn from_headers(headers: &HeaderMap, received_at: Instant) -> Option<CacheControl> {
        let mut lines = headers.get_all(CACHE_CONTROL).iter().peekable();
        lines.peek()?;

        let mut value = CacheControl::default();
        let mut max_age = None;
        let mut s_maxage = None;
        for member in lines.flat_map(|line| list_members(line.as_bytes())) {
            let (name, argument) = split_directive(member);
            match name.to_ascii_lowercase().as_slice() {
                b"no-store" => value.no_store = true,
                b"no-cache" => value.no_cache = true,
                b"private" => value.private = true,
                b"public" => value.public = true,
                b"must-revalidate" => value.must_revalidate = true,
                b"proxy-revalidate" => value.proxy_revalidate = true,
                b"no-transform" => value.no_transform = true,
                b"must-understand" => value.must_understand = true,
                b"immutable" => value.immutable = true,
                b"max-age" => keep_smallest(&mut max_age, seconds(argument)),
                b"s-maxage" => keep_smallest(&mut s_maxage, seconds(argument)),
                b"stale-while-revalidate" => {
                    keep_smallest(&mut value.stale_while_revalidate, seconds(argument))
                }
                b"stale-if-error" => keep_smallest(&mut value.stale_if_error, seconds(argument)),
                _ => {}
            }
        }

        if value.no_store {
            return Some(CacheControl::NO_STORE);
        }
        if value.private {
            value.public = false;
        }
        let age = age(headers);
        value.max_age = max_age.map(|lifetime| Expiry::after(received_at, lifetime, age));
        value.s_maxage = s_maxage.map(|lifetime| Expiry::after(received_at, lifetime, age));
        Some(value)
    }
}

/// Splits a header line into its comma-separated members, ignoring commas inside quoted strings
/// and skipping empty members (RFC 9110 §5.6.1).
fn list_members(line: &[u8]) -> impl Iterator<Item = &[u8]> {
    let mut members = Vec::new();
    let mut start = 0;
    let mut quoted = false;
    let mut escaped = false;
    for (index, &byte) in line.iter().enumerate() {
        if quoted {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                quoted = false;
            }
        } else if byte == b'"' {
            quoted = true;
        } else if byte == b',' {
            members.push(&line[start..index]);
            start = index + 1;
        }
    }
    members.push(&line[start..]);
    members
        .into_iter()
        .map(<[u8]>::trim_ascii)
        .filter(|member| !member.is_empty())
}

/// Splits `name=argument` into its name and argument; a bare `name` has no argument.
fn split_directive(member: &[u8]) -> (&[u8], Option<&[u8]>) {
    match member.iter().position(|&byte| byte == b'=') {
        Some(index) => (
            member[..index].trim_ascii(),
            Some(member[index + 1..].trim_ascii()),
        ),
        None => (member, None),
    }
}

fn seconds(argument: Option<&[u8]>) -> Duration {
    argument
        .and_then(|argument| {
            let unquoted = argument
                .strip_prefix(b"\"")
                .and_then(|inner| inner.strip_suffix(b"\""))
                .unwrap_or(argument);
            delta_seconds(unquoted)
        })
        .unwrap_or_default()
}

/// Reads a non-empty run of digits as seconds, capped at [`MAX_DELTA_SECONDS`].
fn delta_seconds(digits: &[u8]) -> Option<Duration> {
    if digits.is_empty() || !digits.iter().all(u8::is_ascii_digit) {
        return None;
    }
    let seconds = digits.iter().fold(0, |seconds: u64, &digit| {
        (seconds * 10 + u64::from(digit - b'0')).min(MAX_DELTA_SECONDS)
    });
    Some(Duration::from_secs(seconds))
}

/// The response's `Age`, or zero when it has none or it is not a number of seconds (RFC 9111
/// §5.1).
fn age(headers: &HeaderMap) -> Duration {
    headers
        .get(AGE)
        .and_then(|line| list_members(line.as_bytes()).next())
        .and_then(delta_seconds)
        .unwrap_or_default()
}

fn keep_smallest(current: &mut Option<Duration>, candidate: Duration) {
    *current = Some(current.map_or(candidate, |current| current.min(candidate)));
}

#[cfg(test)]
mod tests {
    use std::time::Duration;
    use std::time::Instant;

    use http::HeaderMap;
    use http::header::AGE;
    use http::header::CACHE_CONTROL;

    use crate::CacheControl;

    fn headers(cache_control: &[&str], age: Option<&str>) -> HeaderMap {
        let mut headers = HeaderMap::new();
        for line in cache_control {
            headers.append(CACHE_CONTROL, line.parse().unwrap());
        }
        if let Some(age) = age {
            headers.insert(AGE, age.parse().unwrap());
        }
        headers
    }

    fn parse_at(now: Instant, cache_control: &[&str], age: Option<&str>) -> CacheControl {
        CacheControl::from_headers(&headers(cache_control, age), now).unwrap()
    }

    fn parse(cache_control: &str) -> CacheControl {
        parse_at(Instant::now(), &[cache_control], None)
    }

    #[test]
    fn no_cache_control_header_is_absent() {
        let parsed = CacheControl::from_headers(&headers(&[], Some("10")), Instant::now());
        assert_eq!(parsed, None);
    }

    #[test]
    fn an_empty_header_is_present_with_no_directives() {
        let now = Instant::now();
        assert_eq!(parse_at(now, &[""], None), CacheControl::default());
        assert_eq!(parse_at(now, &[" , ,"], None), CacheControl::default());
    }

    #[test]
    fn directive_names_match_in_any_case() {
        let now = Instant::now();
        for (mixed, lower) in [
            ("Private, max-age=60", "private, max-age=60"),
            ("No-Store, max-age=60", "no-store, max-age=60"),
            ("Max-Age=60", "max-age=60"),
            (
                "NO-CACHE, S-MAXAGE=5, PUBLIC",
                "no-cache, s-maxage=5, public",
            ),
        ] {
            assert_eq!(
                parse_at(now, &[mixed], None),
                parse_at(now, &[lower], None),
                "{mixed}"
            );
        }
    }

    #[test]
    fn a_repeated_directive_keeps_its_strictest_value() {
        let now = Instant::now();
        let value = parse_at(
            now,
            &[
                "max-age=3600, stale-if-error=60",
                "max-age=0, stale-if-error=600",
            ],
            None,
        );
        assert_eq!(value.max_age(now), Some(Duration::ZERO));
        assert_eq!(value.stale_if_error(), Some(Duration::from_secs(60)));

        let value = parse_at(now, &["s-maxage=10, s-maxage=600"], None);
        assert_eq!(value.s_maxage(now), Some(Duration::from_secs(10)));
    }

    #[test]
    fn no_store_drops_every_other_directive() {
        assert_eq!(
            parse("public, max-age=60, no-store"),
            CacheControl::NO_STORE
        );
    }

    #[test]
    fn private_overrides_public() {
        let value = parse("public, private");
        assert!(value.private());
        assert!(!value.public());
    }

    #[test]
    fn field_lists_read_as_bare_directives_and_keep_their_commas() {
        let now = Instant::now();
        let value = parse_at(
            now,
            &[r#"no-cache="Set-Cookie, X-Token", private="a,\"b", max-age=5"#],
            None,
        );
        assert!(value.no_cache());
        assert!(value.private());
        assert_eq!(value.max_age(now), Some(Duration::from_secs(5)));
    }

    #[test]
    fn quoted_seconds_and_unknown_directives_are_accepted() {
        let now = Instant::now();
        let value = parse_at(now, &[r#"max-age="60", community="UCI", x-ext"#], None);
        assert_eq!(value.max_age(now), Some(Duration::from_secs(60)));
    }

    #[test]
    fn large_seconds_are_capped() {
        let now = Instant::now();
        let value = parse_at(
            now,
            &["stale-while-revalidate=99999999999999999999999"],
            None,
        );
        assert_eq!(
            value.stale_while_revalidate(),
            Some(Duration::from_secs(1 << 31))
        );
    }

    #[test]
    fn age_shortens_lifetimes() {
        let now = Instant::now();
        let value = parse_at(now, &["max-age=60, s-maxage=30"], Some("20"));
        assert_eq!(value.max_age(now), Some(Duration::from_secs(40)));
        assert_eq!(value.s_maxage(now), Some(Duration::from_secs(10)));
        assert_eq!(value.shared_max_age(now), Some(Duration::from_secs(10)));

        let value = parse_at(now, &["max-age=60"], Some("90"));
        assert_eq!(value.max_age(now), Some(Duration::ZERO));
    }

    #[test]
    fn an_invalid_age_is_ignored() {
        let now = Instant::now();
        let value = parse_at(now, &["max-age=60"], Some("soon"));
        assert_eq!(value.max_age(now), Some(Duration::from_secs(60)));
    }

    #[test]
    fn lifetimes_count_down_from_when_the_response_was_received() {
        let received_at = Instant::now();
        let value = parse_at(received_at, &["max-age=60"], None);
        let later = received_at + Duration::from_secs(45);
        assert_eq!(value.max_age(later), Some(Duration::from_secs(15)));
        assert_eq!(
            value.max_age(later + Duration::from_secs(60)),
            Some(Duration::ZERO)
        );
    }

    #[test]
    fn missing_or_invalid_seconds_read_as_zero() {
        let now = Instant::now();
        for header in [
            "max-age, s-maxage=, stale-while-revalidate, stale-if-error",
            "Max-Age=soon, s-maxage=-1, stale-while-revalidate=1.5, stale-if-error=\"\"",
        ] {
            let value = parse_at(now, &[header], None);
            assert_eq!(value.max_age(now), Some(Duration::ZERO), "{header}");
            assert_eq!(value.s_maxage(now), Some(Duration::ZERO), "{header}");
            assert_eq!(
                value.stale_while_revalidate(),
                Some(Duration::ZERO),
                "{header}"
            );
            assert_eq!(value.stale_if_error(), Some(Duration::ZERO), "{header}");
        }
    }

    #[test]
    fn an_invalid_value_is_the_strictest_of_a_repeated_directive() {
        let now = Instant::now();
        let value = parse_at(now, &["public, max-age=600", "max-age=soon"], None);
        assert_eq!(value.max_age(now), Some(Duration::ZERO));
    }

    #[test]
    fn no_store_with_an_invalid_value_is_no_store() {
        assert_eq!(parse("no-store, max-age="), CacheControl::NO_STORE);
        assert_eq!(parse("max-age=bogus, No-Store"), CacheControl::NO_STORE);
    }
}
