use apollo_errors::Error;

#[derive(Debug, Error)]
enum ErrorWithHelp {
    #[error("Invalid configuration")]
    #[diagnostic(code(config::invalid), help("Check your configuration file for syntax errors"))]
    InvalidConfig,
}

fn main() {}
