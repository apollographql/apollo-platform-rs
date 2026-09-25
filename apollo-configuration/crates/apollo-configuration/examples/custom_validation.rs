use apollo_configuration::ErrorCollector;
use apollo_configuration::configuration;
use std::collections::HashMap;

#[configuration]
struct HeaderOverride {
    name: String,
    value: String,
}

#[configuration]
struct Config {
    #[config(validate = unique_headers)]
    headers: Vec<HeaderOverride>,
}

fn unique_headers(headers: &[HeaderOverride], mut errors: ErrorCollector<'_>) {
    let mut seen_headers = HashMap::new();

    for (index, header) in headers.iter().enumerate() {
        if let Some(prev_index) = seen_headers.insert(&header.name, index) {
            let labels: Vec<_> = [
                errors
                    .nest(prev_index)
                    .label("header first overridden here"),
                errors.nest(index).label("header overridden again here"),
            ]
            .into_iter()
            .flatten()
            .collect();
            errors.report(miette::diagnostic!(
                code = "example::duplicate_header",
                labels = labels,
                "each header name can only be overridden once"
            ));
        }
    }
}

fn main() -> miette::Result<()> {
    let parser = apollo_configuration::ConfigParser::<Config>::builder()
        .build()
        .map_err(miette::Report::new)?;

    let _config = parser
        .parse_yaml(
            r#"
        headers:
          - { name: example_name, value: example_value }
          - { name: other_name, value: xxx }
    "#,
        )
        .expect("no duplicates: parses correctly");

    parser
        .parse_yaml(
            r#"
        headers:
          - { name: example_name, value: example_value }
          - { name: other_name, value: xxx }
          - { name: example_name, value: duplicate }
    "#,
        )
        .map_err(miette::Report::new)?;

    Ok(())
}
