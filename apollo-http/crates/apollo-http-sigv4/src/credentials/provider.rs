use std::sync::Arc;
use std::time::{Duration, SystemTime};

use apollo_http_client::{HttpClient, HttpClientConfig, HttpClientError};
use aws_config::sts::AssumeRoleProvider;
use aws_config::{BehaviorVersion, SdkConfig};
use aws_credential_types::Credentials as AwsCredentials;
use aws_credential_types::provider::{
    ProvideCredentials, SharedCredentialsProvider, future::ProvideCredentials as ProvideFuture,
};
use aws_smithy_async::time::{SharedTimeSource, SystemTimeSource};
use aws_types::region::Region;
use tokio::sync::Mutex;

use super::http_client::SmithyHttpClientAdapter;
use super::{MIN_REMAINING_DURATION, RETRY_DURATION};
use crate::config::{
    AssumeRoleCredentials, Credentials, DefaultChainCredentials, HardcodedCredentials,
};

/// Auto-refreshing AWS credential provider.
///
/// Caches credentials in memory and refreshes them ahead of expiry. Cloning
/// shares the cache.
#[derive(Clone, Debug)]
pub(crate) struct AwsCredentialsProvider(Arc<Inner>);

#[derive(Debug)]
enum Inner {
    Static(AwsCredentials),
    Refreshing {
        loader: SharedCredentialsProvider,
        time_source: SharedTimeSource,
        state: Mutex<CacheState>,
    },
}

#[derive(Debug, Default)]
struct CacheState {
    cached: Option<AwsCredentials>,
    next_retry_at: Option<SystemTime>,
}

impl AwsCredentialsProvider {
    /// Build a provider from the supplied credentials configuration. The
    /// supplied region is used for STS calls and for region-aware default
    /// chain resolution. `http_config` configures the HTTP client used for
    /// credential-resolution traffic (STS, IMDS, SSO); it is unused for
    /// [`Credentials::Hardcoded`].
    ///
    /// # Errors
    ///
    /// Returns the underlying [`HttpClientError`] if the credential-resolution
    /// HTTP client cannot be constructed — typically a rustls TLS-init failure
    /// caused by a missing or unreadable native root certificate store.
    pub(crate) async fn new(
        credentials: &Credentials,
        region: Region,
        http_config: &HttpClientConfig,
    ) -> Result<Self, HttpClientError> {
        let time_source = SharedTimeSource::new(SystemTimeSource::new());
        let inner = match credentials {
            Credentials::Hardcoded(HardcodedCredentials {
                access_key_id,
                secret_access_key,
            }) => {
                let creds = AwsCredentials::from_keys(
                    access_key_id.clone(),
                    secret_access_key.unredact().clone(),
                    None,
                );
                Inner::Static(creds)
            }
            Credentials::DefaultChain(DefaultChainCredentials { profile_name }) => {
                let base_config = build_base_config(
                    region,
                    time_source.clone(),
                    profile_name.as_deref(),
                    http_config,
                )
                .await?;
                let loader = base_config
                    .credentials_provider()
                    .expect("aws_config::defaults() always supplies a credentials provider");
                Inner::Refreshing {
                    loader,
                    time_source,
                    state: Mutex::new(CacheState::default()),
                }
            }
            Credentials::AssumeRole(AssumeRoleCredentials {
                role_arn,
                session_name,
                external_id,
            }) => {
                let base_config =
                    build_base_config(region.clone(), time_source.clone(), None, http_config)
                        .await?;
                let mut builder = AssumeRoleProvider::builder(role_arn.clone())
                    .session_name(session_name.clone())
                    .region(region);
                if let Some(eid) = external_id {
                    builder = builder.external_id(eid.clone());
                }
                let provider = builder.configure(&base_config).build().await;
                Inner::Refreshing {
                    loader: SharedCredentialsProvider::new(provider),
                    time_source,
                    state: Mutex::new(CacheState::default()),
                }
            }
        };
        Ok(Self(Arc::new(inner)))
    }

    /// Wraps a pre-built [`SharedCredentialsProvider`] in the same refreshing
    /// cache the public constructors produce. Intended for tests that need to
    /// drive credential resolution from a scripted provider without spinning
    /// up the credential-resolution HTTP client.
    #[cfg(test)]
    pub(crate) fn from_shared(
        loader: SharedCredentialsProvider,
        time_source: SharedTimeSource,
    ) -> Self {
        Self(Arc::new(Inner::Refreshing {
            loader,
            time_source,
            state: Mutex::new(CacheState::default()),
        }))
    }
}

/// Build an [`SdkConfig`] whose outbound HTTP traffic flows through
/// [`apollo_http_client`] — so credential-resolution requests (IMDS, SSO,
/// STS) emit the platform's standard OTel metrics and spans.
async fn build_base_config(
    region: Region,
    time_source: SharedTimeSource,
    profile_name: Option<&str>,
    http_config: &HttpClientConfig,
) -> Result<SdkConfig, HttpClientError> {
    let http_client = HttpClient::new(http_config)?;
    let http_client = SmithyHttpClientAdapter::new(http_client);
    let mut loader = aws_config::defaults(BehaviorVersion::latest())
        .http_client(http_client)
        .region(region)
        .time_source(time_source);
    if let Some(name) = profile_name {
        loader = loader.profile_name(name);
    }
    Ok(loader.load().await)
}

impl ProvideCredentials for AwsCredentialsProvider {
    fn provide_credentials<'a>(&'a self) -> ProvideFuture<'a>
    where
        Self: 'a,
    {
        ProvideFuture::new(async move {
            match &*self.0 {
                Inner::Static(creds) => Ok(creds.clone()),
                Inner::Refreshing {
                    loader,
                    time_source,
                    state,
                } => refresh_or_serve_cached(loader, time_source, state).await,
            }
        })
    }
}

async fn refresh_or_serve_cached(
    loader: &SharedCredentialsProvider,
    time_source: &SharedTimeSource,
    state: &Mutex<CacheState>,
) -> Result<AwsCredentials, aws_credential_types::provider::error::CredentialsError> {
    let mut state = state.lock().await;
    let now = time_source.now();

    if let Some(creds) = &state.cached
        && !needs_refresh(creds, now)
    {
        return Ok(creds.clone());
    }

    if let Some(retry_at) = state.next_retry_at
        && now < retry_at
        && let Some(creds) = &state.cached
        && !is_expired(creds, now)
    {
        return Ok(creds.clone());
    }

    match loader.provide_credentials().await {
        Ok(creds) => {
            state.cached = Some(creds.clone());
            state.next_retry_at = None;
            Ok(creds)
        }
        Err(err) => {
            state.next_retry_at = Some(now + RETRY_DURATION);
            if let Some(creds) = &state.cached
                && !is_expired(creds, now)
            {
                return Ok(creds.clone());
            }
            Err(err)
        }
    }
}

/// Credentials with no expiry never refresh; otherwise refresh once the
/// remaining lifetime is at or below `MIN_REMAINING_DURATION`.
fn needs_refresh(creds: &AwsCredentials, now: SystemTime) -> bool {
    match creds.expiry() {
        None => false,
        Some(exp) => remaining(exp, now) <= MIN_REMAINING_DURATION,
    }
}

fn is_expired(creds: &AwsCredentials, now: SystemTime) -> bool {
    match creds.expiry() {
        None => false,
        Some(exp) => now >= exp,
    }
}

fn remaining(expiry: SystemTime, now: SystemTime) -> Duration {
    expiry.duration_since(now).unwrap_or(Duration::ZERO)
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::sync::Mutex as StdMutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use apollo_redaction::Redacted;
    use aws_credential_types::provider::error::CredentialsError as AwsCredsError;
    use aws_smithy_async::time::TimeSource;

    use super::*;

    /// A scripted [`ProvideCredentials`] used to drive the cache in tests.
    ///
    /// Each call pops the next scripted response and increments a call
    /// counter. Cloning shares the script and counter so a single mock can
    /// observe calls from any cloned provider.
    #[derive(Clone, Debug)]
    struct ScriptedProvider {
        responses: Arc<StdMutex<VecDeque<Result<AwsCredentials, AwsCredsError>>>>,
        calls: Arc<AtomicUsize>,
    }

    impl ScriptedProvider {
        fn new(responses: Vec<Result<AwsCredentials, AwsCredsError>>) -> Self {
            Self {
                responses: Arc::new(StdMutex::new(responses.into())),
                calls: Arc::new(AtomicUsize::new(0)),
            }
        }

        fn call_count(&self) -> usize {
            self.calls.load(Ordering::SeqCst)
        }
    }

    impl ProvideCredentials for ScriptedProvider {
        fn provide_credentials<'a>(&'a self) -> ProvideFuture<'a>
        where
            Self: 'a,
        {
            ProvideFuture::new(async move {
                self.calls.fetch_add(1, Ordering::SeqCst);
                self.responses
                    .lock()
                    .unwrap()
                    .pop_front()
                    .expect("scripted provider exhausted")
            })
        }
    }

    /// A controllable [`TimeSource`]. The time only advances when the test
    /// explicitly calls [`ManualTime::advance`].
    #[derive(Clone, Debug)]
    struct ManualTime(Arc<StdMutex<SystemTime>>);

    impl ManualTime {
        fn new(start: SystemTime) -> Self {
            Self(Arc::new(StdMutex::new(start)))
        }

        fn advance(&self, by: Duration) {
            let mut now = self.0.lock().unwrap();
            *now += by;
        }

        fn shared(&self) -> SharedTimeSource {
            SharedTimeSource::new(self.clone())
        }
    }

    impl TimeSource for ManualTime {
        fn now(&self) -> SystemTime {
            *self.0.lock().unwrap()
        }
    }

    fn creds_with_lifetime(now: SystemTime, lifetime: Duration) -> AwsCredentials {
        AwsCredentials::new("AKIDEXAMPLE", "secret", None, Some(now + lifetime), "test")
    }

    fn refreshing(loader: ScriptedProvider, time: SharedTimeSource) -> AwsCredentialsProvider {
        AwsCredentialsProvider(Arc::new(Inner::Refreshing {
            loader: SharedCredentialsProvider::new(loader),
            time_source: time,
            state: Mutex::new(CacheState::default()),
        }))
    }

    #[tokio::test]
    async fn default_chain_source_constructs() {
        // Smoke-test: the default-chain branch wires the builder up and
        // produces a refreshing provider. We do not call
        // `provide_credentials` — that would require ambient AWS state.
        let _provider = AwsCredentialsProvider::new(
            &Credentials::DefaultChain(DefaultChainCredentials {
                profile_name: Some("nonexistent-profile".into()),
            }),
            Region::new("us-east-1"),
            &HttpClientConfig::default(),
        )
        .await
        .expect("provider builds");
    }

    #[tokio::test]
    async fn assume_role_source_constructs() {
        // Smoke-test: the assume-role branch wires the STS provider up.
        // Construction does not call STS — the assume-role call happens
        // lazily on `provide_credentials`, which we do not invoke here.
        let _provider = AwsCredentialsProvider::new(
            &Credentials::AssumeRole(AssumeRoleCredentials {
                role_arn: "arn:aws:iam::123456789012:role/test-role".into(),
                session_name: "test-session".into(),
                external_id: Some("test-external-id".into()),
            }),
            Region::new("us-east-1"),
            &HttpClientConfig::default(),
        )
        .await
        .expect("provider builds");
    }

    #[tokio::test]
    async fn static_credentials_returned_without_refresh() {
        let provider = AwsCredentialsProvider::new(
            &Credentials::Hardcoded(HardcodedCredentials {
                access_key_id: "AKIDEXAMPLE".into(),
                secret_access_key: Redacted::new("secret".into()),
            }),
            Region::new("us-east-1"),
            &HttpClientConfig::default(),
        )
        .await
        .expect("provider builds");

        let first = provider.provide_credentials().await.expect("ok");
        let second = provider.provide_credentials().await.expect("ok");

        assert_eq!(first.access_key_id(), "AKIDEXAMPLE");
        assert_eq!(second.access_key_id(), "AKIDEXAMPLE");
        assert_eq!(first.secret_access_key(), "secret");
        // Static credentials carry no expiry — they never refresh.
        assert!(first.expiry().is_none());
    }

    #[tokio::test]
    async fn cached_creds_returned_when_above_threshold() {
        let start = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        let time = ManualTime::new(start);
        let scripted = ScriptedProvider::new(vec![Ok(creds_with_lifetime(
            start,
            Duration::from_secs(3600),
        ))]);
        let provider = refreshing(scripted.clone(), time.shared());

        let _first = provider.provide_credentials().await.expect("ok");
        time.advance(Duration::from_secs(60));
        let _second = provider.provide_credentials().await.expect("ok");

        // 1h credential, 1m elapsed — well above the 5m threshold, so no second load.
        assert_eq!(scripted.call_count(), 1);
    }

    #[tokio::test]
    async fn refresh_triggered_when_below_threshold() {
        let start = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        let time = ManualTime::new(start);
        let scripted = ScriptedProvider::new(vec![
            Ok(creds_with_lifetime(start, Duration::from_secs(600))),
            Ok(creds_with_lifetime(
                start + Duration::from_secs(360),
                Duration::from_secs(3600),
            )),
        ]);
        let provider = refreshing(scripted.clone(), time.shared());

        let _first = provider.provide_credentials().await.expect("ok");
        time.advance(Duration::from_secs(360));
        let second = provider.provide_credentials().await.expect("ok");

        assert_eq!(scripted.call_count(), 2);
        // The second response carries an expiry > first response's 10-minute
        // lifetime, proving the returned creds came from the refresh, not
        // the cache.
        assert!(second.expiry().expect("has expiry") > start + Duration::from_secs(600));
    }

    #[tokio::test]
    async fn boundary_returns_cached_during_retry_backoff() {
        // Covers the boundary the cache must serve: remaining < 5min, in
        // retry-backoff, cached not yet expired => return cached without
        // calling the loader.
        let start = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        let time = ManualTime::new(start);
        let scripted = ScriptedProvider::new(vec![
            Ok(creds_with_lifetime(start, Duration::from_secs(600))),
            // Refresh fails, putting the cache in retry-backoff.
            Err(AwsCredsError::not_loaded("simulated failure")),
            // Should NOT be consumed during the backoff window.
            Ok(creds_with_lifetime(
                start + Duration::from_secs(360),
                Duration::from_secs(3600),
            )),
        ]);
        let provider = refreshing(scripted.clone(), time.shared());

        // Prime the cache, then move to T+5m1s — past the threshold.
        let first = provider.provide_credentials().await.expect("ok");
        time.advance(Duration::from_secs(301));
        // Triggers refresh, which fails; cached creds (still ~5min remaining) are returned.
        let _failed_refresh = provider.provide_credentials().await.expect("ok");
        assert_eq!(scripted.call_count(), 2);

        // Within the 1-minute retry window: should NOT call the loader.
        time.advance(Duration::from_secs(30));
        let backoff = provider.provide_credentials().await.expect("ok");
        assert_eq!(scripted.call_count(), 2);
        // Same expiry as the original cached credential — proves the
        // backoff path served the cache rather than the third scripted
        // response.
        assert_eq!(backoff.expiry(), first.expiry());
    }

    #[tokio::test]
    async fn failed_refresh_keeps_cached_until_expiry() {
        let start = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        let time = ManualTime::new(start);
        let scripted = ScriptedProvider::new(vec![
            Ok(creds_with_lifetime(start, Duration::from_secs(600))),
            Err(AwsCredsError::not_loaded("simulated failure")),
        ]);
        let provider = refreshing(scripted.clone(), time.shared());

        let first = provider.provide_credentials().await.expect("ok");
        // Cross the refresh threshold; refresh fails; cached still valid (~3 min).
        time.advance(Duration::from_secs(420));
        let stale = provider.provide_credentials().await.expect("ok");
        // Same expiry as the primed credential — proves the failure path
        // continues to serve the cache. (access_key_id is hardcoded across
        // scripted responses, so cannot distinguish cache from refresh.)
        assert_eq!(stale.expiry(), first.expiry());
        assert_eq!(scripted.call_count(), 2);
    }

    #[tokio::test]
    async fn failed_refresh_retries_after_one_minute() {
        let start = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        let time = ManualTime::new(start);
        let scripted = ScriptedProvider::new(vec![
            Ok(creds_with_lifetime(start, Duration::from_secs(600))),
            Err(AwsCredsError::not_loaded("simulated failure")),
            Ok(creds_with_lifetime(
                start + Duration::from_secs(370),
                Duration::from_secs(3600),
            )),
        ]);
        let provider = refreshing(scripted.clone(), time.shared());

        let _first = provider.provide_credentials().await.expect("ok");
        // Cross threshold and trigger failing refresh.
        time.advance(Duration::from_secs(301));
        let _stale = provider.provide_credentials().await.expect("ok");
        assert_eq!(scripted.call_count(), 2);

        // Past the 1-minute retry window: loader is called again.
        time.advance(Duration::from_secs(70));
        let refreshed = provider.provide_credentials().await.expect("ok");
        assert_eq!(scripted.call_count(), 3);
        assert!(refreshed.expiry().expect("has expiry") > start + Duration::from_secs(370));
    }

    #[tokio::test]
    async fn expired_cache_with_failing_loader_returns_error() {
        let start = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        let time = ManualTime::new(start);
        let scripted = ScriptedProvider::new(vec![
            Ok(creds_with_lifetime(start, Duration::from_secs(600))),
            Err(AwsCredsError::not_loaded("simulated failure")),
        ]);
        let provider = refreshing(scripted.clone(), time.shared());

        let _first = provider.provide_credentials().await.expect("ok");
        // Push past the cached creds' expiry time.
        time.advance(Duration::from_secs(700));
        let result = provider.provide_credentials().await;
        assert!(
            result.is_err(),
            "expired cache and failed refresh must error"
        );
    }

    #[tokio::test]
    async fn cloned_provider_shares_cache() {
        let start = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        let time = ManualTime::new(start);
        let scripted = ScriptedProvider::new(vec![Ok(creds_with_lifetime(
            start,
            Duration::from_secs(3600),
        ))]);
        let provider = refreshing(scripted.clone(), time.shared());
        let clone = provider.clone();

        let _a = provider.provide_credentials().await.expect("ok");
        let _b = clone.provide_credentials().await.expect("ok");

        // Both calls share the cache populated by the first request.
        assert_eq!(scripted.call_count(), 1);
    }
}
