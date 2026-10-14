//! Child processes that cannot outlive the test process.

use std::ffi::OsStr;
use std::fs::File;
use std::path::Path;
use std::process::ChildStdin;
use std::process::Command;
use std::process::Stdio;
use std::sync::Mutex;
use std::sync::PoisonError;
use std::time::Duration;
use std::time::Instant;

use crate::Error;

/// Runs `"$0" "$@"` in the background and kills it with `SIGKILL` as soon as the shell's stdin
/// reaches end of file. The test process holds the only write end of that pipe, so the program
/// dies however the test process exits, including `SIGKILL`, and also on macOS, which has no
/// parent-death signal.
const WATCHDOG: &str = r#"
exec 3<&0 </dev/null
"$0" "$@" 3<&- &
s=$!
( read -r _ <&3; kill -9 "$s" 2>/dev/null ) &
w=$!
exec 3<&-
wait "$s"; c=$?
kill "$w" 2>/dev/null
exit "$c"
"#;

/// Held across every spawn. On macOS, std creates a child's stdio pipes and only then marks them
/// close-on-exec, so a spawn on another thread in between hands those pipe ends to its own child.
/// A server holding a copy of another watchdog's stdin keeps that watchdog from ever seeing end of
/// file, and dropping its [`Watched`] then waits forever.
static SPAWN: Mutex<()> = Mutex::new(());

/// How long a process may take to exec and become ready.
const START_TIMEOUT: Duration = Duration::from_secs(10);

/// Why a process failed to start.
pub(crate) enum StartError {
    /// The port it was given is taken; retry on another.
    AddressInUse,
    Failed(Error),
}

/// A program running under the watchdog. Dropping it kills the program and waits for it to exit.
pub(crate) struct Watched {
    watchdog: std::process::Child,
    stdin: Option<ChildStdin>,
}

impl Watched {
    /// Run `program` with `args`, writing its output to `log`, and wait until `ready` returns a
    /// value.
    pub(crate) async fn start<T, F, Fut>(
        program: &Path,
        args: impl IntoIterator<Item = impl AsRef<OsStr>>,
        log: &Path,
        mut ready: F,
    ) -> Result<(Self, T), StartError>
    where
        F: FnMut() -> Fut,
        Fut: Future<Output = Option<T>>,
    {
        let output = File::create(log).map_err(|err| StartError::Failed(err.into()))?;
        let mut command = Command::new("/bin/sh");
        command
            .arg("-c")
            .arg(WATCHDOG)
            .arg(program)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(
                output
                    .try_clone()
                    .map_err(|err| StartError::Failed(err.into()))?,
            )
            .stderr(output);
        let mut watched = spawn(command, program).await.map_err(StartError::Failed)?;

        let started = Instant::now();
        loop {
            if let Some(status) = watched
                .watchdog
                .try_wait()
                .map_err(|err| StartError::Failed(err.into()))?
            {
                let log = read_log(log);
                if log.to_ascii_lowercase().contains("address already in use") {
                    return Err(StartError::AddressInUse);
                }
                return Err(StartError::Failed(Error::Startup(format!(
                    "{} exited with {status}:\n{log}",
                    program.display()
                ))));
            }
            if let Some(value) = ready().await {
                return Ok((watched, value));
            }
            if started.elapsed() > START_TIMEOUT {
                drop(watched);
                return Err(StartError::Failed(Error::Startup(format!(
                    "{} was not ready after {START_TIMEOUT:?}:\n{}",
                    program.display(),
                    read_log(log)
                ))));
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }
}

impl Drop for Watched {
    fn drop(&mut self) {
        self.stdin.take();
        let _ = self.watchdog.wait();
    }
}

/// Spawn on a thread of its own: exec can stall while the OS scans a new executable, and the
/// startup timeout must still fire. A runtime waits for its blocking-pool threads when it shuts
/// down, so a stalled exec there would hang the test even after the timeout. When a late exec
/// completes, its watchdog is dropped with the unsent result, which kills the program.
async fn spawn(mut command: Command, program: &Path) -> Result<Watched, Error> {
    let (sender, spawned) = tokio::sync::oneshot::channel();
    std::thread::spawn(move || {
        let spawned = {
            let _serial = SPAWN.lock().unwrap_or_else(PoisonError::into_inner);
            command.spawn()
        };
        let _ = sender.send(spawned);
    });
    let mut watchdog = match tokio::time::timeout(START_TIMEOUT, spawned).await {
        Ok(Ok(spawned)) => spawned?,
        Ok(Err(_)) => return Err(Error::Startup("the spawning thread panicked".to_owned())),
        Err(_) => {
            return Err(Error::Startup(format!(
                "exec of {} did not complete within {START_TIMEOUT:?}",
                program.display()
            )));
        }
    };
    let stdin = watchdog.stdin.take();
    Ok(Watched { watchdog, stdin })
}

/// The last lines of a process's log, for error messages.
fn read_log(log: &Path) -> String {
    let log = std::fs::read_to_string(log).unwrap_or_default();
    let lines: Vec<&str> = log.lines().collect();
    lines[lines.len().saturating_sub(20)..].join("\n")
}
