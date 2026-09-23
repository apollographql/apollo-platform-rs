use crate::rate_limit::store::Namespace;
use crate::rate_limit::store::StoreKey;
use crate::rate_limit::store::redis::RedisScriptRunner;
use crate::rate_limit::store::redis::Script;
use crate::rate_limit::store::redis::ScriptReply;
use apollo_redis_client::RedisClient;
use apollo_redis_client::redis::Value;
use bytes::Bytes;
use std::future::Future;
use tower::BoxError;

/// A [`RedisScriptRunner`] over an [`apollo_redis_client::RedisClient`].
///
/// Each call borrows a pooled connection and runs the script with redis-rs's script helper,
/// which loads the script and retries once after `NOSCRIPT`. The client's response timeout
/// applies to each command separately, so recovering a missing script can take up to three
/// timeouts. Waiting for a pooled connection is bounded by the client's connection timeout.
///
/// A script that was already sent when its caller gave up still runs once on Redis; it is never
/// sent again.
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
/// let runner = RedisRsScriptRunner::new(client, Namespace::new("checkout-prod")?)?;
/// let checks = RedisGlobalCheck::new(runner);
/// # Ok(()) }
/// ```
#[derive(Clone)]
pub struct RedisRsScriptRunner {
    client: RedisClient,
    namespace: Namespace,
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
    /// Create a runner that writes every key under `namespace`.
    ///
    /// # Errors
    /// Returns [`RunnerError::ResendingClient`] for a Redis Cluster client created with
    /// [`RedisClient::new`], which may resend commands.
    pub fn new(client: RedisClient, namespace: Namespace) -> Result<Self, RunnerError> {
        if !client.sends_at_most_once() {
            return Err(RunnerError::ResendingClient);
        }
        Ok(Self { client, namespace })
    }
}

impl RedisScriptRunner for RedisRsScriptRunner {
    fn is_cluster(&self) -> bool {
        self.client.is_cluster()
    }

    fn run(
        &self,
        script: &'static Script,
        keys: Vec<StoreKey>,
        args: Vec<Bytes>,
    ) -> impl Future<Output = Result<ScriptReply, BoxError>> + Send {
        let mut invocation = script.redis_rs().prepare_invoke();
        for key in &keys {
            invocation.key(key.to_redis_key(&self.namespace));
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
