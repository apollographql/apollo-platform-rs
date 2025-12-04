use apollo_errors::Error;

#[derive(Debug, Error)]
enum ErrorWithSeverity {
    #[error("Deprecated API usage")]
    #[diagnostic(code(api::deprecated), severity(Warning))]
    DeprecatedApi,
}

fn main() {}
