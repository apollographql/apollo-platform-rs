//! Servers never outlive the test that started them.

mod common;

use std::io::BufRead;
use std::io::BufReader;
use std::os::unix::process::CommandExt;
use std::process::Command;
use std::process::Stdio;
use std::time::Duration;
use std::time::Instant;

use apollo_redis_test::Standalone;
use nix::sys::signal::SigHandler;
use nix::sys::signal::Signal;
use nix::unistd::Pid;

/// Set for the child test process that [`servers_die_with_the_test_process`] starts.
const HOLD: &str = "APOLLO_REDIS_TEST_HOLD_SERVERS";

/// Long enough for the watchdog to kill a server and for the server to be reaped.
const EXIT_LIMIT: Duration = Duration::from_secs(5);

async fn assert_exits(pids: &[u32]) {
    for &pid in pids {
        common::eventually(&format!("server {pid} exits"), EXIT_LIMIT, || async move {
            !common::exists(pid)
        })
        .await;
    }
}

#[tokio::test]
async fn servers_die_when_their_topology_is_dropped() {
    let topology = Standalone::start().await.unwrap();
    let pid = topology.server().pid().unwrap();

    drop(topology);

    assert!(!common::exists(pid));
}

/// Servers started at the same moment must not inherit each other's watchdog pipes, or dropping
/// one waits forever for a watchdog whose stdin never closes.
#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn servers_started_at_once_all_die_when_dropped() {
    let starts: Vec<_> = (0..48).map(|_| tokio::spawn(Standalone::start())).collect();
    let mut topologies = Vec::new();
    for start in starts {
        topologies.push(start.await.unwrap().unwrap());
    }
    let pids: Vec<u32> = topologies
        .iter()
        .map(|topology| topology.server().pid().unwrap())
        .collect();

    drop(topologies);

    assert!(pids.iter().all(|&pid| !common::exists(pid)));
}

#[tokio::test]
async fn servers_die_when_a_test_panics() {
    let (pid_sender, pid) = tokio::sync::oneshot::channel();
    let test = tokio::spawn(async move {
        let topology = Standalone::start().await.unwrap();
        pid_sender.send(topology.server().pid().unwrap()).unwrap();
        panic!("deliberate");
    });

    assert!(test.await.unwrap_err().is_panic());
    assert_exits(&[pid.await.unwrap()]).await;
}

/// Kills a copy of this test binary that is holding servers, in each way a test run can end, and
/// checks its servers die with it.
#[tokio::test]
async fn servers_die_with_the_test_process() {
    for (signal, whole_group) in [
        (Signal::SIGKILL, false),
        (Signal::SIGKILL, true),
        (Signal::SIGTERM, false),
        (Signal::SIGINT, false),
    ] {
        let mut holder = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "hold_servers", "--ignored", "--nocapture"])
            .env(HOLD, "1")
            .process_group(0)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let pids: Vec<u32> = BufReader::new(holder.stdout.take().unwrap())
            .lines()
            .map_while(Result::ok)
            .find_map(|line| {
                let pids = line.strip_prefix("PIDS ")?;
                Some(pids.split(' ').map(|pid| pid.parse().unwrap()).collect())
            })
            .expect("the holder reports its servers");

        let holder_pid = Pid::from_raw(i32::try_from(holder.id()).unwrap());
        if whole_group {
            nix::sys::signal::killpg(holder_pid, signal).unwrap();
        } else {
            nix::sys::signal::kill(holder_pid, signal).unwrap();
        }
        let deadline = Instant::now() + EXIT_LIMIT;
        while holder.try_wait().unwrap().is_none() {
            if Instant::now() > deadline {
                holder.kill().unwrap();
                panic!("the holder survived {signal}");
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }

        assert_exits(&pids).await;
    }
}

#[tokio::test]
#[ignore = "run by servers_die_with_the_test_process"]
async fn hold_servers() {
    if std::env::var_os(HOLD).is_none() {
        return;
    }
    // A parent that ignores these signals, such as a shell running tests in the background,
    // passes that on, and each case needs the default action of ending the process.
    for signal in [Signal::SIGINT, Signal::SIGTERM] {
        // SAFETY: restoring the default action installs no handler.
        unsafe { nix::sys::signal::signal(signal, SigHandler::SigDfl) }.unwrap();
    }
    let topologies = [
        Standalone::start().await.unwrap(),
        Standalone::start().await.unwrap(),
    ];
    let pids: Vec<String> = topologies
        .iter()
        .map(|topology| topology.server().pid().unwrap().to_string())
        .collect();
    println!("PIDS {}", pids.join(" "));
    tokio::time::sleep(Duration::from_secs(60)).await;
}
