use apollo_errors::Error;

#[derive(Debug, Error)]
enum ErrorWithUrl {
    #[error("Database connection failed")]
    #[diagnostic(code(db::connection_failed), url("https://docs.example.com/errors/db-connection"))]
    ConnectionFailed,
}

fn main() {}
