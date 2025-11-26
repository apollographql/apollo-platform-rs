use apollo_errors::Error;

#[derive(Error)]
enum ErrorWithSeverity {
    #[error("Deprecated API usage")]
    #[diagnostic(code(api::deprecated), severity(Warning))]
    DeprecatedApi,
}

fn main() {}
