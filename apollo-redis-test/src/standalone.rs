use crate::Error;
use crate::Server;

/// A single server.
pub struct Standalone {
    server: Server,
}

impl Standalone {
    /// Start a server and return once it answers.
    ///
    /// # Errors
    /// Fails when no server binary is found or the server does not start.
    pub async fn start() -> Result<Self, Error> {
        let server = Server::start(|_| Vec::new()).await?;
        Ok(Self { server })
    }

    /// The server.
    pub fn server(&self) -> &Server {
        &self.server
    }
}
