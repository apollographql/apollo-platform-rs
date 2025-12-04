use apollo_errors::Error;

#[derive(Debug, Error)]
#[error_props(code_prefix = "MY_APP")]
enum ErrorWithPrefix {
    #[error("Something went wrong")]
    #[diagnostic(code(test::error))]
    TestError,
}

fn main() {}
