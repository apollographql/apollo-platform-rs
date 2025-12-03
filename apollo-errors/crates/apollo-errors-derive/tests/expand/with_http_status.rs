use apollo_errors::Error;

#[derive(Debug, Error)]
enum ErrorWithHttpStatus {
    #[error("Resource not found")]
    #[diagnostic(code(resource::not_found))]
    #[http_status(404)]
    NotFound,

    #[error("Unauthorized access")]
    #[diagnostic(code(auth::unauthorized))]
    #[http_status(401)]
    Unauthorized,

    #[error("Internal server error")]
    #[diagnostic(code(server::internal))]
    InternalError, // Default 500
}

fn main() {}
