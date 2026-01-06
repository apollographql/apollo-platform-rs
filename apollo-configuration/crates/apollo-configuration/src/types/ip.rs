//! Validate implementations for IP address types.
//!
//! IP addresses use native serde support, so no custom serde helpers are needed.

use std::net::IpAddr;
use std::net::Ipv4Addr;
use std::net::Ipv6Addr;

use crate::Validate;

impl Validate for IpAddr {}
impl Validate for Ipv4Addr {}
impl Validate for Ipv6Addr {}
