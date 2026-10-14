//! Candidate ports for processes that bind their own listeners.
//!
//! Nothing here reserves a port. The process binds it and the caller retries with a fresh
//! candidate when the bind fails, so no other process can take the port between choosing and
//! binding it.

use std::collections::hash_map::RandomState;
use std::hash::BuildHasher;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;

/// Below the Linux (32768+) and macOS (49152+) ephemeral ranges, so the kernel never hands a
/// candidate to an outgoing connection.
const LOW: u16 = 10_000;
const HIGH: u16 = 32_000;

/// Attempts before giving up on finding a free port.
pub(crate) const ATTEMPTS: usize = 32;

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// A pseudo-random port in `LOW..HIGH`, independent across calls and processes.
pub(crate) fn candidate() -> u16 {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let hash = RandomState::new().hash_one((std::process::id(), n));
    let offset = u16::try_from(hash % u64::from(HIGH - LOW)).expect("offset is below HIGH - LOW");
    LOW + offset
}
