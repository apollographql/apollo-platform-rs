//! `CLUSTER NODES` snapshot — the cluster's current view of who is primary for which slot range
//! and which replicas point at each primary.

use std::collections::HashMap;
use std::fmt::Debug;

use crate::cluster::ClusterError;
use crate::cluster::TestCluster;
use crate::node::NodeHandle;

/// A snapshot of the cluster's topology, as observed by one surviving node.
///
/// Construct via [`TestCluster::topology`]. Topology may change underfoot (e.g. when a primary
/// fails over to a replica), so re-fetch when you need the current picture.
pub struct ClusterTopology<'fixture> {
    pub(crate) fixture: &'fixture TestCluster,
    pub(crate) primaries: Vec<PrimaryRecord>,
}

impl Debug for ClusterTopology<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut f = f.debug_tuple("ClusterTopology");
        for primary in &self.primaries {
            f.field(primary);
        }
        f.finish()
    }
}

#[derive(Debug)]
pub(crate) struct PrimaryRecord {
    pub(crate) node_index: usize,
    pub(crate) slots: Vec<SlotRange>,
    pub(crate) replica_indices: Vec<usize>,
}

impl<'fixture> ClusterTopology<'fixture> {
    /// Iterates over every primary the cluster reports.
    pub fn primaries(&self) -> impl Iterator<Item = PrimaryView<'_, 'fixture>> + '_ {
        self.primaries.iter().map(move |record| PrimaryView {
            fixture: self.fixture,
            record,
        })
    }

    /// Returns the primary responsible for `slot`, if any.
    pub fn primary_for_slot(&self, slot: u16) -> Option<PrimaryView<'_, 'fixture>> {
        self.primaries
            .iter()
            .find(|p| p.slots.iter().any(|s| s.contains(slot)))
            .map(|record| PrimaryView {
                fixture: self.fixture,
                record,
            })
    }

    /// Returns the primary responsible for the given `key`, if any.
    pub fn primary_for_key(&self, key: &str) -> Option<PrimaryView<'_, 'fixture>> {
        self.primary_for_slot(keyslot(key))
    }
}

/// A primary node observed in a [`ClusterTopology`] snapshot, with the slots it owns and the
/// replicas pointing at it.
pub struct PrimaryView<'topo, 'fixture> {
    fixture: &'fixture TestCluster,
    record: &'topo PrimaryRecord,
}

impl<'topo, 'fixture: 'topo> PrimaryView<'topo, 'fixture> {
    /// Returns the node handle for this primary.
    pub fn handle(&self) -> NodeHandle<'fixture> {
        self.fixture.node_handle(self.record.node_index)
    }

    /// Returns the slot ranges this primary owns.
    pub fn slots(&self) -> &'topo [SlotRange] {
        &self.record.slots
    }

    /// Iterates over the replica node handles pointing at this primary.
    pub fn replicas(&self) -> impl Iterator<Item = NodeHandle<'fixture>> + 'topo {
        let fixture = self.fixture;
        self.record
            .replica_indices
            .iter()
            .map(move |&i| fixture.node_handle(i))
    }
}

/// An inclusive range of slot numbers owned by a primary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlotRange {
    /// First slot in the range.
    pub start: u16,
    /// Last slot in the range, inclusive.
    pub end: u16,
}

impl SlotRange {
    /// Returns whether `slot` falls within this range.
    pub fn contains(self, slot: u16) -> bool {
        self.start <= slot && slot <= self.end
    }
}

/// Compute the Redis cluster key slot for a key according to the [documented algorithm][].
///
/// [documented algorithm]: https://redis.io/docs/latest/operate/oss_and_stack/reference/cluster-spec/#key-distribution-model
fn keyslot(key: &str) -> u16 {
    let bytes = key.as_bytes();
    let segment = if let Some(open) = bytes.iter().position(|&b| b == b'{') {
        let rest = &bytes[open + 1..];
        if let Some(close) = rest.iter().position(|&b| b == b'}') {
            if close > 0 { &rest[..close] } else { bytes }
        } else {
            bytes
        }
    } else {
        bytes
    };
    crc16::State::<crc16::XMODEM>::calculate(segment) % 16384
}

/// Parses `CLUSTER NODES` output. The fixture's configured node list is used to map each
/// announced `ip:port` back to its configured node index.
///
/// `proxy_client_port_to_index` maps every node's `cluster-announce-port` back to its
/// configured index in the fixture.
/// TODO(@goto-bus-stop): this should not be part of parsing
/// instead do it after the fact
pub(crate) fn parse_cluster_nodes(
    output: &str,
    proxy_client_port_to_index: &HashMap<u16, usize>,
) -> Result<Vec<PrimaryRecord>, ClusterError> {
    // First pass: parse every line. Build (id → ParsedNode).
    let mut parsed: Vec<ParsedNode> = Vec::new();
    for line in output.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let node = parse_line(line, proxy_client_port_to_index)?;
        parsed.push(node);
    }

    // Build id → configured-index for replica lookup.
    let id_to_index: HashMap<&str, usize> = parsed.iter().map(|n| (n.id, n.node_index)).collect();

    // Second pass: gather primaries with their slots, then attach replicas.
    let mut primaries: Vec<PrimaryRecord> = parsed
        .iter()
        .filter(|n| n.is_primary)
        .map(|p| PrimaryRecord {
            node_index: p.node_index,
            slots: p.slots.clone(),
            replica_indices: Vec::new(),
        })
        .collect();

    for replica in parsed.iter().filter(|n| !n.is_primary) {
        let Some(master_index) = id_to_index.get(replica.master_id) else {
            // Replica whose master we didn't see in this snapshot — skip rather than error.
            continue;
        };
        if let Some(primary) = primaries.iter_mut().find(|p| p.node_index == *master_index) {
            primary.replica_indices.push(replica.node_index);
        }
    }

    Ok(primaries)
}

struct ParsedNode<'a> {
    id: &'a str,
    master_id: &'a str,
    is_primary: bool,
    node_index: usize,
    slots: Vec<SlotRange>,
}

fn parse_line<'a>(
    line: &'a str,
    // TODO(@goto-bus-stop): this should not be part of parsing
    // instead do it after the fact
    proxy_client_port_to_index: &HashMap<u16, usize>,
) -> Result<ParsedNode<'a>, ClusterError> {
    let mut fields = line.split_whitespace();
    let id = fields.next().ok_or_else(|| ClusterError::ParseTopology {
        message: format!("missing node id in `{line}`"),
    })?;
    let addr = fields.next().ok_or_else(|| ClusterError::ParseTopology {
        message: format!("missing address in `{line}`"),
    })?;
    let flags = fields.next().ok_or_else(|| ClusterError::ParseTopology {
        message: format!("missing flags in `{line}`"),
    })?;
    let master_id = fields.next().ok_or_else(|| ClusterError::ParseTopology {
        message: format!("missing master-id in `{line}`"),
    })?;
    // Skip ping-sent, pong-recv, epoch, link-state.
    for _ in 0..4 {
        fields.next();
    }

    let announced_port = parse_announced_port(addr).ok_or_else(|| ClusterError::ParseTopology {
        message: format!("address `{addr}` did not parse as ip:port@cport"),
    })?;
    let node_index = *proxy_client_port_to_index
        .get(&announced_port)
        .ok_or_else(|| ClusterError::ParseTopology {
            message: format!("announced port {announced_port} does not match any configured node"),
        })?;

    let is_primary = flags.split(',').any(|f| f == "master");

    let mut slots = Vec::new();
    if is_primary {
        for token in fields {
            // Skip importing/migrating annotations like "[5461-<-<id>]" or "[5461->-<id>]".
            if token.starts_with('[') {
                continue;
            }
            slots.push(
                parse_slot_range(token).ok_or_else(|| ClusterError::ParseTopology {
                    message: format!("could not parse slot token `{token}`"),
                })?,
            );
        }
    }

    Ok(ParsedNode {
        id,
        master_id,
        is_primary,
        node_index,
        slots,
    })
}

/// Extracts the announce port from an `ip:port@cport[,hostname]` address.
fn parse_announced_port(addr: &str) -> Option<u16> {
    // Drop any trailing `,hostname` and `@cport`.
    let before_at = addr.split('@').next()?;
    let port = before_at.rsplit(':').next()?;
    port.parse().ok()
}

fn parse_slot_range(token: &str) -> Option<SlotRange> {
    if let Some((start, end)) = token.split_once('-') {
        Some(SlotRange {
            start: start.parse().ok()?,
            end: end.parse().ok()?,
        })
    } else {
        let slot: u16 = token.parse().ok()?;
        Some(SlotRange {
            start: slot,
            end: slot,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_three_primary_three_replica_topology() {
        // Real-world-shaped output, with ports 10001..10006 announced.
        let output = "\
aaa11111 127.0.0.1:10001@20001 myself,master - 0 0 1 connected 0-5460
bbb22222 127.0.0.1:10002@20002 master - 0 1700000000 2 connected 5461-10922
ccc33333 127.0.0.1:10003@20003 master - 0 1700000000 3 connected 10923-16383
ddd44444 127.0.0.1:10004@20004 slave aaa11111 0 1700000000 1 connected
eee55555 127.0.0.1:10005@20005 slave bbb22222 0 1700000000 2 connected
fff66666 127.0.0.1:10006@20006 slave ccc33333 0 1700000000 3 connected
";

        let ports = HashMap::from([
            (10001, 0),
            (10002, 1),
            (10003, 2),
            (10004, 3),
            (10005, 4),
            (10006, 5),
        ]);
        let primaries = parse_cluster_nodes(output, &ports).unwrap();

        assert_eq!(primaries.len(), 3);

        assert_eq!(primaries[0].node_index, 0);
        assert_eq!(
            primaries[0].slots,
            vec![SlotRange {
                start: 0,
                end: 5460,
            }]
        );
        assert_eq!(primaries[0].replica_indices, vec![3]);

        assert_eq!(primaries[1].node_index, 1);
        assert_eq!(
            primaries[1].slots,
            vec![SlotRange {
                start: 5461,
                end: 10922,
            }]
        );
        assert_eq!(primaries[1].replica_indices, vec![4]);

        assert_eq!(primaries[2].node_index, 2);
        assert_eq!(primaries[2].replica_indices, vec![5]);
    }

    #[test]
    fn slot_range_contains_is_inclusive() {
        let range = SlotRange {
            start: 0,
            end: 5460,
        };
        assert!(range.contains(0));
        assert!(range.contains(5460));
        assert!(!range.contains(5461));
    }

    #[test]
    fn parse_skips_migration_annotations() {
        let output = "\
aaa11111 127.0.0.1:10001@20001 myself,master - 0 0 1 connected 0-5460 [5461-<-bbb22222]
bbb22222 127.0.0.1:10002@20002 master - 0 0 2 connected 5462-10922
";
        let ports = HashMap::from([(10001, 0), (10002, 1)]);
        let primaries = parse_cluster_nodes(output, &ports).unwrap();
        assert_eq!(primaries[0].slots.len(), 1);
        assert_eq!(primaries[0].slots[0].end, 5460);
    }

    #[test]
    fn parse_rejects_unknown_announce_port() {
        let output = "aaa11111 127.0.0.1:99999@20001 myself,master - 0 0 1 connected 0-16383\n";
        let ports = HashMap::from([(10001, 0)]);
        let err = parse_cluster_nodes(output, &ports).unwrap_err();
        assert!(matches!(err, ClusterError::ParseTopology { .. }));
    }

    #[test]
    fn keyslot_regular_inputs() {
        // CRC16 of the empty string is 0.
        assert_eq!(keyslot(""), 0);
        // Standard XMODEM CRC16 check value: CRC16("123456789") = 0x31C3 = 12739 < 16384.
        assert_eq!(keyslot("123456789"), 12739);
        // All results are in [0, 16383].
        for key in [
            "a",
            "foo",
            "hello",
            "test:key:123",
            "x".repeat(1000).as_str(),
        ] {
            assert!(keyslot(key) < 16384, "slot for {key:?} is out of range");
        }
    }

    /// Check that hash tagging follows the rules set out in https://redis.io/docs/latest/operate/oss_and_stack/reference/cluster-spec/#hash-tags
    #[test]
    fn keyslot_custom_hash_tag() {
        assert_eq!(
            keyslot("{user1000}.following"),
            keyslot("{user1000}.followers"),
            "should use the key between {{}} for the hash",
        );

        assert_ne!(
            keyslot("foo{}{bar}"),
            keyslot("bar"),
            "the first {{}} pair is empty, should hash the whole key"
        );

        assert_eq!(
            keyslot("foo{{bar}}zap"),
            keyslot("{bar"),
            "hash segment must use first }}, not necessarily balanced"
        );
        assert_eq!(
            keyslot("{{bar}}"),
            keyslot("{bar"),
            "hash segment must use first }}, not necessarily balanced"
        );

        assert_eq!(
            keyslot("foo{bar}{zap}"),
            keyslot("bar"),
            "first {{}} pair must be used"
        );
    }
}
