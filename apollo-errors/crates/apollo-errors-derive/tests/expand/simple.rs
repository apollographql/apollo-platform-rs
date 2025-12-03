use apollo_errors::Error;

#[derive(Debug, Error)]
enum SimpleError {
    #[error("Something went wrong")]
    #[diagnostic(code(test::simple))]
    Simple,
}

fn main() {}
