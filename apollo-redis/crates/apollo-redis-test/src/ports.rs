//! One-shot host-port allocation.

use std::io;
use std::net::TcpListener;

/// Allocates `count` distinct local ports by binding short-lived listeners to
/// `127.0.0.1:0`, reading the kernel-assigned ports, then dropping the listeners
/// so testcontainers can publish the same numbers. There is an irreducible race
/// window between the drop and the Docker process binding, which is acceptable
/// for the workspace's testcontainers crates but tracked separately for hardening.
pub(crate) fn allocate(count: usize) -> io::Result<Vec<u16>> {
    let mut listeners = Vec::with_capacity(count);
    for _ in 0..count {
        listeners.push(TcpListener::bind(("127.0.0.1", 0))?);
    }
    let ports: io::Result<Vec<u16>> = listeners
        .iter()
        .map(|l| l.local_addr().map(|addr| addr.port()))
        .collect();
    drop(listeners);
    ports
}
