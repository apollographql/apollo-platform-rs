/// Error type for Redis client operations.
#[derive(Debug, thiserror::Error)]
pub enum RedisError {
    /// A Redis protocol or connection error.
    #[error(transparent)]
    Redis(#[from] redis::RedisError),
}
