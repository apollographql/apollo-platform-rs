use apollo_errors::Error;

#[derive(Error)]
enum ErrorWithFields {
    #[error("Invalid port")]
    #[diagnostic(code(config::invalid_port))]
    InvalidPort {
        #[extension]
        port: u16,

        #[extension]
        config_file: String,
    },
}

fn main() {}
