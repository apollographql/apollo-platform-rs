use std::time::Duration;

use crate::CacheControl;
use crate::cache_control::Expiry;

/// The `Cache-Control` values of several upstream responses, combined so the result is no more
/// permissive than any of them.
///
/// Add each upstream's parsed value with [`add`](Combined::add), in any order, and read the
/// result with [`finish`](Combined::finish). Combining is order- and grouping-independent:
/// [`merge`](Combined::merge) two `Combined` values built from parts of the inputs and the result
/// is the same as adding every input to one.
///
/// | Directive | In the result when |
/// | --- | --- |
/// | `no-store` | any input has it, or any input had no `Cache-Control` header |
/// | `private`, `no-cache`, `must-revalidate`, `proxy-revalidate`, `no-transform`, `must-understand` | any input has it |
/// | `public`, `immutable`, `stale-while-revalidate`, `stale-if-error` | every input has it; the windows take the smallest |
/// | `max-age` | any input has it: the shortest lifetime left, or `max-age=0` when another input has none |
/// | `s-maxage` | any input has it: the shortest of each input's `s-maxage`, or its `max-age` when it has none, under the same rule |
///
/// So `public, max-age=300` with `private` gives `private, max-age=0`, while `private` with
/// `private` stays `private`.
///
/// # Example
///
/// ```
/// use std::time::{Duration, Instant};
///
/// use apollo_http_cache_control::{CacheControl, Combined};
/// use http::HeaderMap;
/// use http::header::CACHE_CONTROL;
///
/// let now = Instant::now();
/// let parse = |header: &str| -> Option<CacheControl> {
///     let mut headers = HeaderMap::new();
///     headers.insert(CACHE_CONTROL, header.parse().unwrap());
///     CacheControl::from_headers(&headers, now)
/// };
///
/// let combined: Combined = [parse("public, max-age=300"), parse("public, max-age=60")]
///     .into_iter()
///     .collect();
/// let value = combined.finish();
/// assert!(value.public());
/// assert_eq!(value.max_age(now), Some(Duration::from_secs(60)));
///
/// // A response with no Cache-Control header makes the result `no-store`.
/// let combined: Combined = [parse("public, max-age=300"), None].into_iter().collect();
/// assert_eq!(combined.finish(), CacheControl::NO_STORE);
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Combined {
    added: bool,
    no_store: bool,
    no_cache: bool,
    private: bool,
    must_revalidate: bool,
    proxy_revalidate: bool,
    no_transform: bool,
    must_understand: bool,
    lacks_public: bool,
    lacks_immutable: bool,
    max_age: Lifetime,
    any_s_maxage: bool,
    shared_max_age: Lifetime,
    stale_while_revalidate: Window,
    stale_if_error: Window,
}

/// The earliest expiry among the inputs that set one, and whether any input set none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Lifetime {
    earliest: Option<Expiry>,
    lacking: bool,
}

impl Lifetime {
    fn add(&mut self, expiry: Option<Expiry>) {
        self.merge(Lifetime {
            earliest: expiry,
            lacking: expiry.is_none(),
        });
    }

    fn merge(&mut self, other: Lifetime) {
        self.earliest = smallest(self.earliest, other.earliest);
        self.lacking |= other.lacking;
    }

    /// An input with no lifetime counts as already expired, but only once another input sets
    /// one: inputs that all set none combine to none, so combining a value with itself leaves it
    /// unchanged.
    fn finish(self) -> Option<Expiry> {
        self.earliest.map(|earliest| {
            if self.lacking {
                Expiry::Expired
            } else {
                earliest
            }
        })
    }
}

/// The smallest window among the inputs, and whether any input lacked one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Window {
    smallest: Option<Duration>,
    lacking: bool,
}

impl Window {
    fn add(&mut self, window: Option<Duration>) {
        self.merge(Window {
            smallest: window,
            lacking: window.is_none(),
        });
    }

    fn merge(&mut self, other: Window) {
        self.smallest = smallest(self.smallest, other.smallest);
        self.lacking |= other.lacking;
    }

    fn finish(self) -> Option<Duration> {
        self.smallest.filter(|_| !self.lacking)
    }
}

fn smallest<T: Ord>(a: Option<T>, b: Option<T>) -> Option<T> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

impl Combined {
    /// Nothing combined yet. Finishes to [`CacheControl::NO_STORE`].
    pub fn new() -> Combined {
        Combined::default()
    }

    /// Adds one upstream response's value, as returned by [`CacheControl::from_headers`].
    ///
    /// `None`, a response with no `Cache-Control` header, counts as `no-store`: nothing said
    /// that response may be cached or shared. To apply a default of your own to such a
    /// response, add a value in its place instead.
    pub fn add(&mut self, value: Option<&CacheControl>) {
        let value = value.unwrap_or(&CacheControl::NO_STORE);
        self.added = true;
        self.no_store |= value.no_store;
        self.no_cache |= value.no_cache;
        self.private |= value.private;
        self.must_revalidate |= value.must_revalidate;
        self.proxy_revalidate |= value.proxy_revalidate;
        self.no_transform |= value.no_transform;
        self.must_understand |= value.must_understand;
        self.lacks_public |= !value.public;
        self.lacks_immutable |= !value.immutable;
        self.max_age.add(value.max_age);
        self.any_s_maxage |= value.s_maxage.is_some();
        self.shared_max_age.add(value.s_maxage.or(value.max_age));
        self.stale_while_revalidate
            .add(value.stale_while_revalidate);
        self.stale_if_error.add(value.stale_if_error);
    }

    /// Adds every value combined in `other`, as if each had been added here.
    pub fn merge(&mut self, other: &Combined) {
        self.added |= other.added;
        self.no_store |= other.no_store;
        self.no_cache |= other.no_cache;
        self.private |= other.private;
        self.must_revalidate |= other.must_revalidate;
        self.proxy_revalidate |= other.proxy_revalidate;
        self.no_transform |= other.no_transform;
        self.must_understand |= other.must_understand;
        self.lacks_public |= other.lacks_public;
        self.lacks_immutable |= other.lacks_immutable;
        self.max_age.merge(other.max_age);
        self.any_s_maxage |= other.any_s_maxage;
        self.shared_max_age.merge(other.shared_max_age);
        self.stale_while_revalidate
            .merge(other.stale_while_revalidate);
        self.stale_if_error.merge(other.stale_if_error);
    }

    /// The combined value.
    ///
    /// Returns [`CacheControl::NO_STORE`] when nothing was added, or when no directive that governs
    /// caching is left: no lifetime, stale window, `public`, `private`, `no-cache`,
    /// `must-revalidate` or `proxy-revalidate`. So `public` combined with `stale-if-error=30` gives
    /// `no-store`.
    pub fn finish(&self) -> CacheControl {
        if !self.added || self.no_store {
            return CacheControl::NO_STORE;
        }
        let value = CacheControl {
            no_store: false,
            no_cache: self.no_cache,
            private: self.private,
            public: !self.lacks_public && !self.private,
            must_revalidate: self.must_revalidate,
            proxy_revalidate: self.proxy_revalidate,
            no_transform: self.no_transform,
            must_understand: self.must_understand,
            immutable: !self.lacks_immutable,
            max_age: self.max_age.finish(),
            s_maxage: self.shared_max_age.finish().filter(|_| self.any_s_maxage),
            stale_while_revalidate: self.stale_while_revalidate.finish(),
            stale_if_error: self.stale_if_error.finish(),
        };
        let governs_caching = value.max_age.is_some()
            || value.s_maxage.is_some()
            || value.stale_while_revalidate.is_some()
            || value.stale_if_error.is_some()
            || value.public
            || value.private
            || value.no_cache
            || value.must_revalidate
            || value.proxy_revalidate;
        if governs_caching {
            value
        } else {
            CacheControl::NO_STORE
        }
    }
}

impl FromIterator<Option<CacheControl>> for Combined {
    fn from_iter<I: IntoIterator<Item = Option<CacheControl>>>(values: I) -> Self {
        let mut combined = Combined::new();
        combined.extend(values);
        combined
    }
}

impl<'a> FromIterator<Option<&'a CacheControl>> for Combined {
    fn from_iter<I: IntoIterator<Item = Option<&'a CacheControl>>>(values: I) -> Self {
        let mut combined = Combined::new();
        for value in values {
            combined.add(value);
        }
        combined
    }
}

impl Extend<Option<CacheControl>> for Combined {
    fn extend<I: IntoIterator<Item = Option<CacheControl>>>(&mut self, values: I) {
        for value in values {
            self.add(value.as_ref());
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;
    use std::time::Instant;

    use http::HeaderMap;
    use http::header::CACHE_CONTROL;

    use crate::CacheControl;
    use crate::Combined;

    fn parse_at(received_at: Instant, header: &str) -> Option<CacheControl> {
        let mut headers = HeaderMap::new();
        headers.insert(CACHE_CONTROL, header.parse().unwrap());
        CacheControl::from_headers(&headers, received_at)
    }

    fn combine_at(now: Instant, inputs: &[Option<&str>]) -> CacheControl {
        inputs
            .iter()
            .map(|input| input.and_then(|header| parse_at(now, header)))
            .collect::<Combined>()
            .finish()
    }

    #[test]
    fn private_wins_over_public_in_either_order() {
        let now = Instant::now();
        for inputs in [
            [Some("public, max-age=300"), Some("private")],
            [Some("private"), Some("public, max-age=300")],
        ] {
            let value = combine_at(now, &inputs);
            assert!(value.private());
            assert!(!value.public());
            assert_eq!(value.max_age(now), Some(Duration::ZERO));
        }
    }

    #[test]
    fn a_response_with_no_header_makes_the_result_no_store() {
        let now = Instant::now();
        for inputs in [
            [Some("public, max-age=300"), None],
            [None, Some("public, max-age=300")],
            [None, None],
        ] {
            assert_eq!(combine_at(now, &inputs), CacheControl::NO_STORE);
        }
    }

    #[test]
    fn a_default_put_in_place_of_a_missing_header_is_combined() {
        let now = Instant::now();
        let fallback = CacheControl::from_headers(&HeaderMap::new(), now)
            .unwrap_or_default()
            .with_default_max_age(Duration::from_secs(30), now);
        let combined: Combined = [parse_at(now, "max-age=300"), Some(fallback)]
            .into_iter()
            .collect();
        let value = combined.finish();
        assert_eq!(value.max_age(now), Some(Duration::from_secs(30)));
        assert!(!value.no_store());
    }

    #[test]
    fn nothing_added_finishes_to_no_store() {
        assert_eq!(Combined::new().finish(), CacheControl::NO_STORE);
    }

    #[test]
    fn no_store_on_any_input_wins() {
        let now = Instant::now();
        let value = combine_at(now, &[Some("public, max-age=300"), Some("No-Store")]);
        assert_eq!(value, CacheControl::NO_STORE);
    }

    #[test]
    fn an_invalid_max_age_on_any_input_gives_max_age_zero() {
        let now = Instant::now();
        for inputs in [
            [Some("public, max-age=300"), Some("public, max-age=soon")],
            [Some("public, max-age="), Some("public, max-age=300")],
        ] {
            let value = combine_at(now, &inputs);
            assert!(value.public());
            assert_eq!(value.max_age(now), Some(Duration::ZERO));
        }
    }

    #[test]
    fn nothing_that_governs_caching_left_finishes_to_no_store() {
        let now = Instant::now();
        let value = combine_at(now, &[Some("public"), Some("stale-if-error=30")]);
        assert_eq!(value, CacheControl::NO_STORE);
    }

    #[test]
    fn a_value_combined_with_itself_is_unchanged() {
        let now = Instant::now();
        let private = parse_at(now, "private").unwrap();
        assert_eq!(
            combine_at(now, &[Some("private"), Some("private")]),
            private
        );
    }

    #[test]
    fn the_shortest_lifetime_left_wins_across_receive_times() {
        let start = Instant::now();
        let later = start + Duration::from_secs(50);
        let combined: Combined = [
            parse_at(start, "public, max-age=100"),
            parse_at(later, "public, max-age=100"),
        ]
        .into_iter()
        .collect();
        let value = combined.finish();
        assert_eq!(value.max_age(later), Some(Duration::from_secs(50)));
        assert!(value.public());
    }

    #[test]
    fn s_maxage_falls_back_to_each_inputs_max_age() {
        let now = Instant::now();
        let value = combine_at(
            now,
            &[Some("public, s-maxage=600"), Some("public, max-age=60")],
        );
        assert_eq!(value.s_maxage(now), Some(Duration::from_secs(60)));
        assert_eq!(value.max_age(now), Some(Duration::ZERO));

        let value = combine_at(now, &[Some("public, s-maxage=600"), Some("public")]);
        assert_eq!(value.s_maxage(now), Some(Duration::ZERO));
    }

    #[test]
    fn stale_windows_need_every_input_and_take_the_smallest() {
        let now = Instant::now();
        let value = combine_at(
            now,
            &[
                Some("max-age=10, stale-while-revalidate=30, stale-if-error=60"),
                Some("max-age=10, stale-while-revalidate=5"),
            ],
        );
        assert_eq!(value.stale_while_revalidate(), Some(Duration::from_secs(5)));
        assert_eq!(value.stale_if_error(), None);
    }

    #[test]
    fn merging_groups_matches_adding_every_input() {
        let now = Instant::now();
        let inputs = [
            parse_at(now, "public, max-age=300, immutable"),
            parse_at(now, "no-cache, max-age=60"),
            parse_at(now, "public, s-maxage=30"),
        ];
        let mut grouped: Combined = inputs[..1].iter().map(Option::as_ref).collect();
        grouped.merge(&inputs[1..].iter().map(Option::as_ref).collect());
        let all: Combined = inputs.iter().map(Option::as_ref).collect();
        assert_eq!(grouped, all);
    }
}
