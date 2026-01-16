use apollo_configuration::configuration;
use apollo_configuration::parse_yaml;
use apollo_configuration::types::{SocketAddr, SocketAddrV4, SocketAddrV6};

#[configuration]
struct SocketConfig {
    #[config(required)]
    address: SocketAddr,
    #[config(required)]
    v4_address: SocketAddrV4,
    #[config(required)]
    v6_address: SocketAddrV6,
}

#[test]
fn socket_addresses_parse() {
    let config: SocketConfig = parse_yaml(
        r#"
        address: 192.168.1.1:8080
        v4_address: 10.0.0.1:3000
        v6_address: "[2001:db8::1]:443"
        "#,
        &Default::default(),
    )
    .unwrap();

    assert_eq!(
        *config.address,
        "192.168.1.1:8080".parse::<std::net::SocketAddr>().unwrap()
    );
    assert_eq!(
        *config.v4_address,
        "10.0.0.1:3000".parse::<std::net::SocketAddrV4>().unwrap()
    );
    assert_eq!(
        *config.v6_address,
        "[2001:db8::1]:443"
            .parse::<std::net::SocketAddrV6>()
            .unwrap()
    );
}

#[test]
fn socket_address_error_includes_value() {
    let result = parse_yaml::<SocketConfig>(
        r#"
        address: not-a-socket
        v4_address: 10.0.0.1:3000
        v6_address: "[::1]:443"
        "#,
        &Default::default(),
    );
    let err = result.expect_err("should fail to parse invalid socket address");
    assert_eq!(
        format!("{err}"),
        "invalid socket address 'not-a-socket': invalid socket address syntax"
    );
}
