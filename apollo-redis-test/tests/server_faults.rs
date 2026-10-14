mod common;

use std::time::Duration;
use std::time::Instant;

use apollo_redis_test::Standalone;
use common::Observed;
use common::WAIT;
use common::observe;
use common::observe_on;
use tokio::io::AsyncReadExt;
use tokio::net::TcpStream;

#[tokio::test]
async fn frozen_server_accepts_connections_but_never_answers() {
    let topology = Standalone::start().await.unwrap();
    let server = topology.server();
    let mut open = TcpStream::connect(("127.0.0.1", server.port()))
        .await
        .unwrap();

    server.freeze().unwrap();

    assert_eq!(observe(server.port(), "PING", WAIT).await, Observed::Silent);
    assert_eq!(observe_on(&mut open, "PING", WAIT).await, Observed::Silent);

    server.thaw().unwrap();

    let mut queued = [0; 7];
    open.read_exact(&mut queued).await.unwrap();
    assert_eq!(&queued, b"+PONG\r\n");
    assert_eq!(
        observe(server.port(), "PING", WAIT).await,
        Observed::Reply("+PONG".into())
    );
}

#[tokio::test]
async fn killed_server_restarts_on_the_same_port() {
    let topology = Standalone::start().await.unwrap();
    let server = topology.server();
    let port = server.port();
    let pid = server.pid().unwrap();

    server.kill();

    assert_eq!(server.pid(), None);
    assert!(!common::exists(pid));
    assert_eq!(observe(port, "PING", WAIT).await, Observed::Refused);

    server.restart().await.unwrap();

    assert_eq!(server.port(), port);
    assert_ne!(server.pid(), Some(pid));
    assert_eq!(
        observe(port, "PING", WAIT).await,
        Observed::Reply("+PONG".into())
    );
}

#[tokio::test]
async fn client_pause_holds_every_command_until_it_expires() {
    let topology = Standalone::start().await.unwrap();
    let server = topology.server();
    let pause = Duration::from_secs(2);
    let paused = Instant::now();

    server.client_pause(pause).await.unwrap();

    assert_eq!(
        observe(server.port(), "GET k", WAIT).await,
        Observed::Silent
    );
    assert_eq!(
        observe(server.port(), "CLIENT UNPAUSE", WAIT).await,
        Observed::Silent
    );
    assert_eq!(
        observe(server.port(), "GET k", pause).await,
        Observed::Reply("$-1".into())
    );
    assert!(paused.elapsed() >= pause);
}

#[tokio::test]
async fn counters_show_connections_and_calls_from_any_client() {
    let topology = Standalone::start().await.unwrap();
    let server = topology.server();
    let connections = server.connections_received().await.unwrap();
    let gets = server.calls("GET").await.unwrap();

    for _ in 0..3 {
        observe(server.port(), "GET k", WAIT).await;
    }

    assert_eq!(server.calls("GET").await.unwrap(), gets + 3);
    assert_eq!(server.calls("never-run").await.unwrap(), 0);
    // The harness reuses its control connection, so only the three test connections are new.
    assert_eq!(
        server.connections_received().await.unwrap(),
        connections + 3
    );
}

#[tokio::test]
async fn command_to_a_frozen_server_times_out_once() {
    let topology = Standalone::start().await.unwrap();
    let server = topology.server();
    // Leaves a pooled control connection behind for the next command to reuse.
    server.connections_received().await.unwrap();
    server.freeze().unwrap();
    let sent = Instant::now();

    let result = server.connections_received().await;

    let waited = sent.elapsed();
    server.thaw().unwrap();
    assert!(result.is_err());
    assert!(
        waited < Duration::from_secs(3),
        "a timed-out command was retried: waited {waited:?}"
    );
}
