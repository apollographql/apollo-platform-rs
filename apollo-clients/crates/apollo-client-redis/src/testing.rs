/// Test helpers for code that depends on [`RedisConnection`](crate::RedisConnection).
use std::collections::VecDeque;
use std::future::ready;

use crate::ext::cmd_operation;

/// A recorded Redis request, available via [`TestRedisClient::recorded`].
pub struct RecordedRequest {
    /// The operation name (e.g., `"GET"`, `"SET"`, `"PIPELINE"`).
    pub operation: String,
}

/// A test double for [`RedisConnection`](crate::RedisConnection) that records
/// requests and returns pre-loaded responses.
///
/// Implements [`redis::aio::ConnectionLike`], so it works with
/// [`redis::AsyncCommands`] and [`redis::Pipeline::query_async`].
///
/// Use [`TestRedisClient::push_value`] to queue single-command responses and
/// [`TestRedisClient::push_pipeline`] for pipeline responses. Call
/// [`TestRedisClient::with_operation`] before a `query_async` call to give the
/// pipeline a meaningful operation name in the recorded output.
///
/// Panics if a request arrives with no queued response.
///
/// ```no_run
/// use apollo_client_redis::testing::TestRedisClient;
/// use redis::AsyncCommands as _;
///
/// # async fn example() {
/// let mut client = TestRedisClient::default();
/// client.push_value(Ok(redis::Value::BulkString(b"hello".to_vec())));
///
/// let value: Option<String> = client.get("k").await.unwrap();
/// assert_eq!(value, Some("hello".to_string()));
/// assert_eq!(client.recorded()[0].operation, "GET");
/// client.assert_all_consumed();
/// # }
/// ```
#[derive(Default)]
pub struct TestRedisClient {
    value_responses: VecDeque<Result<redis::Value, redis::RedisError>>,
    pipeline_responses: VecDeque<Result<Vec<redis::Value>, redis::RedisError>>,
    recorded: Vec<RecordedRequest>,
    pending_operation: Option<&'static str>,
}

impl TestRedisClient {
    /// Queue a response for the next single-command request.
    pub fn push_value(&mut self, resp: Result<redis::Value, redis::RedisError>) -> &mut Self {
        self.value_responses.push_back(resp);
        self
    }

    /// Queue a response for the next pipeline or transaction request.
    pub fn push_pipeline(
        &mut self,
        resp: Result<Vec<redis::Value>, redis::RedisError>,
    ) -> &mut Self {
        self.pipeline_responses.push_back(resp);
        self
    }

    /// Set the operation name to use for the next pipeline [`query_async`](redis::Pipeline::query_async) call.
    ///
    /// Without this, pipelines are recorded with `"PIPELINE"`.
    pub fn with_operation(&mut self, operation: &'static str) -> &mut Self {
        self.pending_operation = Some(operation);
        self
    }

    /// All requests executed so far, in order.
    pub fn recorded(&self) -> &[RecordedRequest] {
        &self.recorded
    }

    /// Panic if there are queued responses that were never consumed.
    pub fn assert_all_consumed(&self) {
        let remaining = self.value_responses.len() + self.pipeline_responses.len();
        assert!(remaining == 0, "TestRedisClient: {remaining} unconsumed response(s)");
    }
}

impl redis::aio::ConnectionLike for TestRedisClient {
    fn req_packed_command<'a>(
        &'a mut self,
        cmd: &'a redis::Cmd,
    ) -> redis::RedisFuture<'a, redis::Value> {
        let operation = cmd_operation(cmd);
        let resp = self.value_responses.pop_front().unwrap_or_else(|| {
            panic!("TestRedisClient: no value response queued for operation '{operation}'")
        });
        self.recorded.push(RecordedRequest { operation });
        Box::pin(ready(resp))
    }

    fn req_packed_commands<'a>(
        &'a mut self,
        _pipeline: &'a redis::Pipeline,
        _offset: usize,
        _count: usize,
    ) -> redis::RedisFuture<'a, Vec<redis::Value>> {
        let operation = self
            .pending_operation
            .take()
            .unwrap_or("PIPELINE")
            .to_string();
        let resp = self.pipeline_responses.pop_front().unwrap_or_else(|| {
            panic!("TestRedisClient: no pipeline response queued for operation '{operation}'")
        });
        self.recorded.push(RecordedRequest { operation });
        Box::pin(ready(resp))
    }

    fn get_db(&self) -> i64 {
        0
    }
}
