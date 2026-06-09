//! Cross-process host-port allocation.

use std::collections::BTreeMap;
use std::fs::OpenOptions;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::net::TcpStream;
use std::ops::Deref;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

// Ports 20000–29999 are below the Linux default ephemeral range (32768+) and the
// macOS/Windows ephemeral range (49152+), so the kernel will never auto-assign them.
const START: u16 = 20_000;
const SIZE: u16 = 10_000;

// Standard TCP TIME_WAIT duration. Ports freed more recently than this are skipped to
// avoid bind failures on reuse.
const TIME_WAIT_COOLDOWN: Duration = Duration::from_secs(60);

fn state_path() -> std::path::PathBuf {
    std::env::temp_dir().join("apollo-redis-test-ports")
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[derive(Clone, Copy)]
enum State {
    InUse,
    /// Unix timestamp (seconds) when the port was last freed.
    Freed(u64),
}

// Registry persisted to the state file.
//
// File format: one port per line. In-use ports have no timestamp; freed ports carry the
// Unix-second timestamp of their last release.
//
//   20001
//   20002
//   20000 1748952000
struct PortRegistry {
    ports: BTreeMap<u16, State>,
}

impl PortRegistry {
    fn read(file: &mut std::fs::File) -> io::Result<Self> {
        let mut buf = String::new();
        file.read_to_string(&mut buf)?;
        let mut ports = BTreeMap::new();
        for line in buf.lines() {
            let mut parts = line.split_whitespace();
            match (
                parts.next().and_then(|s| s.parse().ok()),
                parts.next().and_then(|s| s.parse().ok()),
            ) {
                (Some(port), Some(freed_at)) => {
                    ports.insert(port, State::Freed(freed_at));
                }
                (Some(port), None) => {
                    ports.insert(port, State::InUse);
                }
                _ => {}
            }
        }
        Ok(Self { ports })
    }

    fn write(&self, file: &mut std::fs::File) -> io::Result<()> {
        file.seek(SeekFrom::Start(0))?;
        file.set_len(0)?;
        for (port, state) in &self.ports {
            match state {
                State::InUse => writeln!(file, "{port}")?,
                State::Freed(freed_at) => writeln!(file, "{port} {freed_at}")?,
            }
        }
        Ok(())
    }

    fn allocate(&mut self, count: usize) -> io::Result<Vec<u16>> {
        let now = now_secs();
        let cooldown = TIME_WAIT_COOLDOWN.as_secs();

        let allocated: Vec<u16> = (START..START + SIZE)
            .filter(|p| match self.ports.get(p) {
                None => true,
                Some(State::InUse) => false,
                Some(State::Freed(freed_at)) => now.saturating_sub(*freed_at) >= cooldown,
            })
            .filter(|&p| is_port_free(p))
            .take(count)
            .collect();

        if allocated.len() < count {
            return Err(io::Error::new(
                io::ErrorKind::AddrInUse,
                format!(
                    "only {} of {count} ports available in range",
                    allocated.len()
                ),
            ));
        }

        for &port in &allocated {
            self.ports.insert(port, State::InUse);
        }
        // Prune expired freed entries to keep the file tidy.
        self.ports.retain(
            |_, state| !matches!(state, State::Freed(t) if now.saturating_sub(*t) >= cooldown),
        );

        Ok(allocated)
    }

    fn free(&mut self, ports: &[u16]) {
        let now = now_secs();
        for &port in ports {
            self.ports.insert(port, State::Freed(now));
        }
    }
}

// On loopback, ConnectionRefused is the unambiguous signal that nothing is bound.
// Any other outcome (success, timeout) means the port is occupied.
fn is_port_free(port: u16) -> bool {
    match TcpStream::connect(("127.0.0.1", port)) {
        Err(e) if e.kind() == io::ErrorKind::ConnectionRefused => true,
        _ => false,
    }
}

/// Ports allocated from the reserved range `[20000, 29999]`, released back to the pool on drop.
pub(crate) struct AllocatedPorts(Vec<u16>);

impl AllocatedPorts {
    /// Allocate `count` distinct ports, coordinated across processes via an exclusive lock on a
    /// shared state file.
    pub(crate) fn new(count: usize) -> io::Result<Self> {
        assert!(
            count <= usize::from(SIZE),
            "count {count} exceeds port range size {SIZE}"
        );

        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .open(state_path())?;

        file.lock()?;

        let mut registry = PortRegistry::read(&mut file)?;
        let ports = registry.allocate(count);
        if ports.is_ok() {
            registry.write(&mut file)?;
        }
        file.unlock()?;

        Ok(Self(ports?))
    }
}

impl Deref for AllocatedPorts {
    type Target = [u16];

    fn deref(&self) -> &[u16] {
        &self.0
    }
}

impl Drop for AllocatedPorts {
    fn drop(&mut self) {
        if let Err(e) = release(&self.0) {
            eprintln!(
                "apollo-redis-test: failed to release ports {:?}: {e}",
                self.0
            );
        }
    }
}

fn release(ports: &[u16]) -> io::Result<()> {
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .open(state_path())?;
    file.lock()?;
    let mut registry = PortRegistry::read(&mut file)?;
    registry.free(ports);
    registry.write(&mut file)?;
    file.unlock()?;
    Ok(())
}
