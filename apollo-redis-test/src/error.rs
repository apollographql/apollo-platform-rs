/// Failure to start, control or observe a test server.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The binary was neither named by its environment variable nor found on `PATH`.
    #[error("{binary} not found: set {variable} to its path, or put it on PATH")]
    BinaryNotFound {
        /// The binary that was looked up, such as `redis-server`.
        binary: &'static str,
        /// The environment variable that selects it.
        variable: &'static str,
    },
    /// A process exited or did not answer while starting. Carries the end of its log.
    #[error("failed to start: {0}")]
    Startup(String),
    /// A topology did not reach the expected state in time.
    #[error("not ready: {0}")]
    NotReady(String),
    /// A control command was refused, failed or timed out.
    #[error("control command failed: {0}")]
    Command(String),
    /// An I/O error while preparing or controlling a process.
    #[error(transparent)]
    Io(#[from] std::io::Error),
}
