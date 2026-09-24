use crate::rate_limit::store::redis::GCRA_SCRIPT;
use crate::rate_limit::store::redis::RedisScriptRunner;
use crate::rate_limit::store::redis::ScriptReply;
use apollo_redis_client::RedisClient;
use apollo_redis_client::redis::Script;
use apollo_redis_client::redis::Value;
use bytes::Bytes;
use std::future::Future;
use tower::BoxError;

/// A [`RedisScriptRunner`] over an [`apollo_redis_client::RedisClient`].
///
/// The client's response timeout applies to each command. redis-rs reloads the script after
/// `NOSCRIPT`, so a call that has to reload it can take up to three response timeouts. Waiting for
/// a pooled connection is bounded by the client's connection timeout.
///
/// A script that was already sent when its caller gave up still runs once on Redis; it is never
/// sent again.
///
/// On Redis Cluster, the client this runner requires doesn't follow redirections either, so
/// checks fail with a store error while their slot migrates, once after it moves, and during a
/// failover. See [`RedisClient::new_at_most_once`].
///
/// # Example
/// ```no_run
/// use apollo_qos::rate_limit::store::Namespace;
/// use apollo_qos::rate_limit::store::redis::RedisGlobalCheck;
/// use apollo_qos::rate_limit::store::redis::RedisRsScriptRunner;
/// use apollo_redis_client::RedisClient;
///
/// # fn example(config: apollo_redis_client::config::RedisConfig) -> Result<(), Box<dyn std::error::Error>> {
/// let client = RedisClient::new_at_most_once(config)?;
/// let runner = RedisRsScriptRunner::new(client)?;
/// let checks = RedisGlobalCheck::new(runner, Namespace::new("checkout-prod")?);
/// # Ok(()) }
/// ```
#[derive(Clone)]
pub struct RedisRsScriptRunner {
    client: RedisClient,
    script: Script,
}

/// A client that cannot safely run rate-limit scripts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum RunnerError {
    /// The Redis Cluster client may resend a script after a timeout or dropped connection,
    /// spending quota twice. Create it with [`RedisClient::new_at_most_once`].
    #[error(
        "rate-limit scripts need a client that sends each command at most once; create it with \
         `RedisClient::new_at_most_once`"
    )]
    ResendingClient,
}

impl RedisRsScriptRunner {
    /// Create a runner over `client`.
    ///
    /// # Errors
    /// Returns [`RunnerError::ResendingClient`] for a Redis Cluster client created with
    /// [`RedisClient::new`], which may resend commands.
    pub fn new(client: RedisClient) -> Result<Self, RunnerError> {
        if !client.sends_at_most_once() {
            return Err(RunnerError::ResendingClient);
        }
        Ok(Self {
            client,
            script: Script::new(GCRA_SCRIPT),
        })
    }
}

impl RedisScriptRunner for RedisRsScriptRunner {
    fn is_cluster(&self) -> bool {
        self.client.is_cluster()
    }

    fn run(
        &self,
        keys: Vec<String>,
        args: Vec<Bytes>,
    ) -> impl Future<Output = Result<ScriptReply, BoxError>> + Send {
        let mut invocation = self.script.prepare_invoke();
        for key in &keys {
            invocation.key(key);
        }
        for arg in &args {
            invocation.arg(arg.as_ref());
        }
        async move {
            let mut connection = self.client.get().await?;
            let reply: Value = invocation.invoke_async(&mut connection).await?;
            Ok(convert(reply))
        }
    }
}

fn convert(value: Value) -> ScriptReply {
    match value {
        Value::BulkString(bytes) => ScriptReply::Bulk(Bytes::from(bytes)),
        Value::SimpleString(text) => ScriptReply::Bulk(Bytes::from(text)),
        Value::Array(values) => ScriptReply::Array(values.into_iter().map(convert).collect()),
        _ => ScriptReply::Other,
    }
}
