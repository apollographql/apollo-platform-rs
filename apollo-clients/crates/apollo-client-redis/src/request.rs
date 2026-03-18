use http::Extensions;

/// A Redis request: either a single command or a pipeline.
pub struct RedisRequest {
    /// Arbitrary typed data attached to this request, available to tower middleware layers.
    pub extensions: Extensions,
    pub(crate) payload: Payload,
}

pub(crate) enum Payload {
    Cmd(redis::Cmd),
    Pipeline(redis::Pipeline),
}

impl From<redis::Cmd> for RedisRequest {
    fn from(cmd: redis::Cmd) -> Self {
        Self { extensions: Extensions::new(), payload: Payload::Cmd(cmd) }
    }
}

impl From<redis::Pipeline> for RedisRequest {
    fn from(pipe: redis::Pipeline) -> Self {
        Self { extensions: Extensions::new(), payload: Payload::Pipeline(pipe) }
    }
}
