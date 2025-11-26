use apollo_errors::Error;

#[derive(Error)]
enum ErrorWithRedaction {
    #[error("Auth failed")]
    #[diagnostic(code(auth::failed))]
    Failed {
        #[extension]
        username: String,

        #[extension]
        #[redact(fixed = 4)]
        password: String,
    },
}

fn main() {}
