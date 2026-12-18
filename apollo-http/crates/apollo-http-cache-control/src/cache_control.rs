use std::time::Duration;
use std::time::Instant;

/// The caching rules from one response's `Cache-Control` header.
///
/// Read one from a response with [`CacheControl::from_headers`]. The `max-age` and `s-maxage`
/// readers take the current time and return the lifetime left at that moment.
///
/// [`CacheControl::default`] has no directives.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CacheControl {
    pub(crate) no_store: bool,
    pub(crate) no_cache: bool,
    pub(crate) private: bool,
    pub(crate) public: bool,
    pub(crate) must_revalidate: bool,
    pub(crate) proxy_revalidate: bool,
    pub(crate) no_transform: bool,
    pub(crate) must_understand: bool,
    pub(crate) immutable: bool,
    pub(crate) max_age: Option<Expiry>,
    pub(crate) s_maxage: Option<Expiry>,
    pub(crate) stale_while_revalidate: Option<Duration>,
    pub(crate) stale_if_error: Option<Duration>,
}

/// When a response stops being fresh. `Expired` sorts before every instant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Expiry {
    Expired,
    At(Instant),
}

impl Expiry {
    /// The expiry of a response received at `received_at` that was already `age` old and was
    /// fresh for `lifetime` from when it was generated.
    pub(crate) fn after(received_at: Instant, lifetime: Duration, age: Duration) -> Self {
        match lifetime.checked_sub(age) {
            Some(remaining) if !remaining.is_zero() => received_at
                .checked_add(remaining)
                // An expiry too far ahead for this platform's clock is read as expired, the
                // stricter choice.
                .map_or(Expiry::Expired, Expiry::At),
            _ => Expiry::Expired,
        }
    }

    pub(crate) fn remaining(self, now: Instant) -> Duration {
        match self {
            Expiry::Expired => Duration::ZERO,
            Expiry::At(at) => at.saturating_duration_since(now),
        }
    }
}

impl CacheControl {
    const EMPTY: CacheControl = CacheControl {
        no_store: false,
        no_cache: false,
        private: false,
        public: false,
        must_revalidate: false,
        proxy_revalidate: false,
        no_transform: false,
        must_understand: false,
        immutable: false,
        max_age: None,
        s_maxage: None,
        stale_while_revalidate: None,
        stale_if_error: None,
    };

    /// `no-store` alone: no cache may keep the response.
    pub const NO_STORE: CacheControl = CacheControl {
        no_store: true,
        ..CacheControl::EMPTY
    };

    /// `no-store`: no cache may keep the response.
    pub fn no_store(&self) -> bool {
        self.no_store
    }

    /// `no-cache`: a cache must revalidate the response before every use. A field list, as in
    /// `no-cache="Set-Cookie"`, reads as bare `no-cache`.
    pub fn no_cache(&self) -> bool {
        self.no_cache
    }

    /// `private`: only a cache for a single user may keep the response. A field list reads as
    /// bare `private`.
    pub fn private(&self) -> bool {
        self.private
    }

    /// `public`: a shared cache may keep the response. Never true when [`private`](Self::private)
    /// is.
    pub fn public(&self) -> bool {
        self.public
    }

    /// `must-revalidate`: once stale, the response must be revalidated before any cache uses it.
    pub fn must_revalidate(&self) -> bool {
        self.must_revalidate
    }

    /// `proxy-revalidate`: once stale, the response must be revalidated before a shared cache
    /// uses it.
    pub fn proxy_revalidate(&self) -> bool {
        self.proxy_revalidate
    }

    /// `no-transform`: intermediaries must not change the response content.
    pub fn no_transform(&self) -> bool {
        self.no_transform
    }

    /// `must-understand`: a cache may keep the response only if it implements the status code's
    /// caching rules.
    pub fn must_understand(&self) -> bool {
        self.must_understand
    }

    /// `immutable`: the response will not change while it is fresh, so a client need not
    /// revalidate it.
    pub fn immutable(&self) -> bool {
        self.immutable
    }

    /// The `max-age` left at `now`, or `None` when the header sets none. Zero once the response
    /// is stale.
    pub fn max_age(&self, now: Instant) -> Option<Duration> {
        self.max_age.map(|expiry| expiry.remaining(now))
    }

    /// The `s-maxage` left at `now`, or `None` when the header sets none.
    pub fn s_maxage(&self, now: Instant) -> Option<Duration> {
        self.s_maxage.map(|expiry| expiry.remaining(now))
    }

    /// The lifetime left at `now` for a shared cache: `s-maxage` when set, otherwise `max-age`.
    pub fn shared_max_age(&self, now: Instant) -> Option<Duration> {
        self.s_maxage(now).or_else(|| self.max_age(now))
    }

    /// `stale-while-revalidate`: how long after going stale the response may still be served
    /// while it is revalidated.
    pub fn stale_while_revalidate(&self) -> Option<Duration> {
        self.stale_while_revalidate
    }

    /// `stale-if-error`: how long after going stale the response may still be served when
    /// revalidating it fails.
    pub fn stale_if_error(&self) -> Option<Duration> {
        self.stale_if_error
    }
}
