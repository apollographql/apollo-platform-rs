use apollo_errors::Error;

#[derive(Error)]
enum SimpleError {
    #[error("Something went wrong")]
    #[diagnostic(code(errors::simple))]
    Simple,
}

fn main() {}
