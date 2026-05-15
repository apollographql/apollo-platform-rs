use testcontainers::Image;
use testcontainers::core::ContainerPort;
use testcontainers::core::WaitFor;

const IMAGE: &str = "ghcr.io/shopify/toxiproxy";
const VERSION: &str = "2.12.0";
pub const TOXIPROXY_MANAGEMENT_PORT: u16 = 8474;
pub const TOXIPROXY_PROXY_PORT: u16 = 26379;

/// Module to work with Toxiproxy inside of tests.
///
/// Starts an instance of Toxiproxy based on the Toxiproxy docker image.
#[derive(Default)]
pub struct Toxiproxy {
    _private: (),
}

impl Image for Toxiproxy {
    fn name(&self) -> &str {
        IMAGE
    }

    fn tag(&self) -> &str {
        VERSION
    }

    fn ready_conditions(&self) -> Vec<WaitFor> {
        vec![WaitFor::message_on_either_std(
            "Starting Toxiproxy HTTP server",
        )]
    }

    fn expose_ports(&self) -> &[ContainerPort] {
        static PORTS: &[ContainerPort] = &[
            ContainerPort::Tcp(TOXIPROXY_MANAGEMENT_PORT),
            ContainerPort::Tcp(TOXIPROXY_PROXY_PORT),
        ];

        PORTS
    }
}

// XXX(@goto-bus-stop): Provide a utility that wraps around a different testcontainer?

// XXX(@goto-bus-stop): Maybe provide a client based on apollo-http-client? :)
