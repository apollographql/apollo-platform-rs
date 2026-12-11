use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;

use apollo_configuration::configuration;
use apollo_configuration::types::{
    ByteSize, Duration, HeaderMap, HeaderName, HeaderValue, IpAddr, Ipv4Addr, Ipv6Addr, Method,
    Regex, SocketAddr, SocketAddrV4, SocketAddrV6, Uri, Url,
};
use apollo_redaction::Redacted;
use indexmap::IndexSet;

/// A configuration struct containing all supported types for schema snapshot testing.
#[configuration]
struct AllTypesConfig {
    // Primitives
    #[config(required)]
    bool_field: bool,
    #[config(required)]
    i32_field: i32,
    #[config(required)]
    u32_field: u32,
    #[config(required)]
    i64_field: i64,
    #[config(required)]
    u64_field: u64,
    #[config(required)]
    usize_field: usize,
    #[config(required)]
    string_field: String,
    #[config(required)]
    path_buf_field: PathBuf,

    // URL types
    #[config(required)]
    url_field: Url,

    // IP types
    #[config(required)]
    ip_addr_field: IpAddr,
    #[config(required)]
    ipv4_addr_field: Ipv4Addr,
    #[config(required)]
    ipv6_addr_field: Ipv6Addr,

    // Socket types
    #[config(required)]
    socket_addr_field: SocketAddr,
    #[config(required)]
    socket_addr_v4_field: SocketAddrV4,
    #[config(required)]
    socket_addr_v6_field: SocketAddrV6,

    // HTTP types
    #[config(required)]
    method_field: Method,
    #[config(required)]
    uri_field: Uri,
    #[config(required)]
    header_name_field: HeaderName,
    #[config(required)]
    header_value_field: HeaderValue,
    #[config(required)]
    header_map_field: HeaderMap,

    // Other types
    #[config(required)]
    duration_field: Duration,
    #[config(required)]
    regex_field: Regex,
    #[config(required)]
    byte_size_field: ByteSize,

    // Wrapper types
    option_field: Option<String>,
    #[config(required)]
    vec_field: Vec<String>,
    #[config(required)]
    deque_field: VecDeque<String>,
    #[config(required)]
    hashmap_field: HashMap<String, u64>,
    #[config(required)]
    btreemap_field: BTreeMap<String, u64>,
    #[config(required)]
    arc_field: Arc<str>,
    #[config(required)]
    boxed_slice_field: Box<[Url]>,
    #[config(required)]
    redacted_field: Redacted<String>,
    #[config(required)]
    redacted_url_field: Redacted<Url>,
    #[config(required)]
    index_set_field: IndexSet<String>,
}

#[test]
fn json_schema_snapshot() {
    let schema = schemars::schema_for!(AllTypesConfig);
    insta::assert_json_snapshot!(schema);
}
