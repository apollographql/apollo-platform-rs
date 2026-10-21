use apollo_configuration::ConfigParser;
use apollo_configuration::configuration;

#[configuration]
struct Sampling {
    #[config(required)]
    ratio: f64,
    #[config(default = 0.5)]
    jitter: f32,
}

#[configuration]
enum Value {
    Text(String),
    Number(f64),
}

#[test]
fn float_fields_parse_and_validate() {
    let sampling: Sampling = ConfigParser::builder()
        .build()
        .unwrap()
        .parse_yaml("ratio: 0.25")
        .unwrap();
    assert_eq!(sampling.ratio, 0.25);
    assert_eq!(sampling.jitter, 0.5);

    let value: Value = ConfigParser::builder()
        .build()
        .unwrap()
        .parse_yaml("number: 1.5")
        .unwrap();
    assert!(matches!(value, Value::Number(n) if n == 1.5));
}
