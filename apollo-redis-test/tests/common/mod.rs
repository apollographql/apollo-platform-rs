//! What a raw TCP client sees from a server, so tests check faults without a Redis client.

#![allow(dead_code)]

use std::time::Duration;

use tokio::io::AsyncReadExt;
use tokio::io::AsyncWriteExt;
use tokio::net::TcpStream;

/// Long enough for a healthy local server to answer.
pub const WAIT: Duration = Duration::from_millis(500);

#[derive(Debug, PartialEq)]
pub enum Observed {
    Refused,
    Reply(String),
    Reset,
    Closed,
    Silent,
}

/// Connect, send an inline `command` and report what comes back within `wait`.
pub async fn observe(port: u16, command: &str, wait: Duration) -> Observed {
    match TcpStream::connect(("127.0.0.1", port)).await {
        Ok(mut stream) => observe_on(&mut stream, command, wait).await,
        Err(_) => Observed::Refused,
    }
}

/// Send an inline `command` on an open connection and report what comes back within `wait`.
pub async fn observe_on(stream: &mut TcpStream, command: &str, wait: Duration) -> Observed {
    if stream
        .write_all(format!("{command}\r\n").as_bytes())
        .await
        .is_err()
    {
        return Observed::Reset;
    }
    let mut buf = vec![0; 64 * 1024];
    match tokio::time::timeout(wait, stream.read(&mut buf)).await {
        Err(_) => Observed::Silent,
        Ok(Ok(0)) => Observed::Closed,
        Ok(Ok(n)) => Observed::Reply(String::from_utf8_lossy(&buf[..n]).trim().to_owned()),
        Ok(Err(err)) if err.kind() == std::io::ErrorKind::ConnectionReset => Observed::Reset,
        Ok(Err(err)) => panic!("unexpected read error: {err}"),
    }
}

/// The reply to an inline `command`, panicking on anything else.
pub async fn reply(port: u16, command: &str) -> String {
    match observe(port, command, Duration::from_secs(2)).await {
        Observed::Reply(reply) => reply,
        other => panic!("{command} on {port}: {other:?}"),
    }
}

/// Poll `check` every 50 ms until it holds, panicking with `what` after `limit`.
pub async fn eventually<F, Fut>(what: &str, limit: Duration, mut check: F)
where
    F: FnMut() -> Fut,
    Fut: Future<Output = bool>,
{
    let deadline = tokio::time::Instant::now() + limit;
    while !check().await {
        assert!(
            tokio::time::Instant::now() < deadline,
            "{what} within {limit:?}"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Whether a process with `pid` still exists.
pub fn exists(pid: u32) -> bool {
    let pid = nix::unistd::Pid::from_raw(i32::try_from(pid).unwrap());
    nix::sys::signal::kill(pid, None).is_ok()
}
