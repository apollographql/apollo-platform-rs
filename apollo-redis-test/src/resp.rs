//! A minimal RESP2 client for controlling test servers.
//!
//! The harness drives servers with its own client so it never becomes one of the clients under
//! test, and so its users do not inherit a second Redis client.

use std::collections::HashMap;
use std::pin::Pin;
use std::sync::LazyLock;
use std::sync::Mutex;
use std::sync::PoisonError;
use std::time::Duration;

use tokio::io::AsyncBufReadExt;
use tokio::io::AsyncReadExt;
use tokio::io::AsyncWriteExt;
use tokio::io::BufReader;
use tokio::net::TcpStream;

use crate::Error;

/// Bounds every command, so a frozen server cannot hang the harness.
const TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Value {
    Simple(String),
    Error(String),
    Integer(i64),
    Bulk(Option<String>),
    Array(Option<Vec<Value>>),
}

impl Value {
    /// The value as text; empty for errors, nulls and arrays.
    pub(crate) fn text(&self) -> String {
        match self {
            Value::Simple(text) | Value::Bulk(Some(text)) => text.clone(),
            Value::Integer(number) => number.to_string(),
            Value::Error(_) | Value::Bulk(None) | Value::Array(_) => String::new(),
        }
    }
}

type Connection = BufReader<TcpStream>;

/// Idle connections by port. Readiness polling sends many commands, and opening a connection for
/// each leaves a socket in `TIME_WAIT` every time; enough parallel topologies then exhaust the
/// ephemeral port range and connecting fails with `EADDRNOTAVAIL`.
static IDLE: LazyLock<Mutex<HashMap<u16, Vec<Connection>>>> = LazyLock::new(Default::default);

/// Send one command to `127.0.0.1:port` and return its reply. An error reply is an error.
pub(crate) async fn command(port: u16, args: &[&str]) -> Result<Value, Error> {
    let fail =
        |reason: String| Error::Command(format!("{} on port {port}: {reason}", args.join(" ")));
    let reply = match take_idle(port) {
        // A pooled connection may belong to a server that has since died, or to the runtime of a
        // test that has ended; either fails with an I/O error, so retry once on a fresh
        // connection. A timeout is returned as it is: the server is alive but not answering, and
        // a retry would double the wait and send the command twice.
        Some(connection) => match exchange(connection, args).await {
            Ok(Err(_)) => connect_and_exchange(port, args).await,
            reply => reply,
        },
        None => connect_and_exchange(port, args).await,
    };
    let (value, connection) = reply
        .map_err(|_| fail(format!("no reply within {TIMEOUT:?}")))?
        .map_err(|err| fail(err.to_string()))?;
    give_back(port, connection);
    match value {
        Value::Error(message) => Err(fail(message)),
        value => Ok(value),
    }
}

/// `INFO <section>` as text.
pub(crate) async fn info(port: u16, section: &str) -> Result<String, Error> {
    Ok(command(port, &["INFO", section]).await?.text())
}

/// The value of `field` in `INFO` or `CLUSTER INFO` text.
pub(crate) fn info_field<'a>(info: &'a str, field: &str) -> Option<&'a str> {
    info.lines()
        .find_map(|line| line.strip_prefix(field)?.strip_prefix(':').map(str::trim))
}

/// Close idle connections to `port`, once its server has gone.
pub(crate) fn forget(port: u16) {
    idle().remove(&port);
}

fn idle() -> std::sync::MutexGuard<'static, HashMap<u16, Vec<Connection>>> {
    IDLE.lock().unwrap_or_else(PoisonError::into_inner)
}

fn take_idle(port: u16) -> Option<Connection> {
    idle().get_mut(&port).and_then(Vec::pop)
}

fn give_back(port: u16, connection: Connection) {
    idle().entry(port).or_default().push(connection);
}

type Reply = Result<std::io::Result<(Value, Connection)>, tokio::time::error::Elapsed>;

async fn connect_and_exchange(port: u16, args: &[&str]) -> Reply {
    tokio::time::timeout(TIMEOUT, async {
        let connection = BufReader::new(TcpStream::connect(("127.0.0.1", port)).await?);
        send(connection, args).await
    })
    .await
}

async fn exchange(connection: Connection, args: &[&str]) -> Reply {
    tokio::time::timeout(TIMEOUT, send(connection, args)).await
}

async fn send(mut connection: Connection, args: &[&str]) -> std::io::Result<(Value, Connection)> {
    connection.get_mut().write_all(&encode(args)).await?;
    let value = read_value(&mut connection).await?;
    Ok((value, connection))
}

fn encode(args: &[&str]) -> Vec<u8> {
    let mut out = format!("*{}\r\n", args.len()).into_bytes();
    for arg in args {
        out.extend_from_slice(format!("${}\r\n{arg}\r\n", arg.len()).as_bytes());
    }
    out
}

fn read_value(
    connection: &mut Connection,
) -> Pin<Box<dyn Future<Output = std::io::Result<Value>> + Send + '_>> {
    Box::pin(async move {
        let mut line = String::new();
        if connection.read_line(&mut line).await? == 0 {
            return Err(std::io::ErrorKind::UnexpectedEof.into());
        }
        let line = line.trim_end_matches("\r\n");
        let invalid = || std::io::Error::new(std::io::ErrorKind::InvalidData, line.to_owned());
        let Some((kind, rest)) = line.split_at_checked(1) else {
            return Err(invalid());
        };
        let number = || rest.parse::<i64>().map_err(|_| invalid());
        Ok(match kind {
            "+" => Value::Simple(rest.to_owned()),
            "-" => Value::Error(rest.to_owned()),
            ":" => Value::Integer(number()?),
            "$" => match usize::try_from(number()?) {
                Err(_) => Value::Bulk(None),
                Ok(length) => {
                    let mut bytes = vec![0; length + 2];
                    connection.read_exact(&mut bytes).await?;
                    bytes.truncate(length);
                    Value::Bulk(Some(String::from_utf8_lossy(&bytes).into_owned()))
                }
            },
            "*" => match usize::try_from(number()?) {
                Err(_) => Value::Array(None),
                Ok(length) => {
                    let mut items = Vec::with_capacity(length);
                    for _ in 0..length {
                        items.push(read_value(connection).await?);
                    }
                    Value::Array(Some(items))
                }
            },
            _ => return Err(invalid()),
        })
    })
}
