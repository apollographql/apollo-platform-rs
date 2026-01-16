use apollo_configuration::configuration;
use apollo_configuration::parse_yaml;
use apollo_configuration::types::{IpAddr, Ipv4Addr, Ipv6Addr};

#[configuration]
struct IpConfig {
    #[config(required)]
    address: IpAddr,
    #[config(required)]
    v4_address: Ipv4Addr,
    #[config(required)]
    v6_address: Ipv6Addr,
}

#[test]
fn ip_addresses_parse() {
    let config: IpConfig = parse_yaml(
        r#"
        address: 192.168.1.1
        v4_address: 10.0.0.1
        v6_address: "2001:db8::1"
        "#,
        &Default::default(),
    )
    .unwrap();

    assert_eq!(
        *config.address,
        std::net::IpAddr::V4(std::net::Ipv4Addr::new(192, 168, 1, 1))
    );
    assert_eq!(*config.v4_address, std::net::Ipv4Addr::new(10, 0, 0, 1));
    assert_eq!(
        *config.v6_address,
        "2001:db8::1".parse::<std::net::Ipv6Addr>().unwrap()
    );
}

#[test]
fn ip_address_error_includes_value() {
    let result = parse_yaml::<IpConfig>(
        r#"
        address: not-an-ip
        v4_address: 10.0.0.1
        v6_address: "::1"
        "#,
        &Default::default(),
    );
    let err = result.expect_err("should fail to parse invalid IP");
    assert_eq!(
        format!("{err}"),
        "invalid IP address 'not-an-ip': invalid IP address syntax"
    );
}
