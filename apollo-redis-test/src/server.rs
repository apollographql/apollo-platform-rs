use std::path::Path;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::MutexGuard;
use std::sync::PoisonError;
use std::time::Duration;

use nix::sys::signal::Signal;
use nix::sys::signal::kill;
use nix::unistd::Pid;
use tempfile::TempDir;

use crate::Error;
use crate::binary;
use crate::child::StartError;
use crate::child::Watched;
use crate::ports;
use crate::resp;

/// The ports a server listens on. Only cluster nodes listen on `bus`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Ports {
    pub(crate) client: u16,
    pub(crate) bus: u16,
}

/// Configuration lines for a server, given the ports it will bind. Called again for every port
/// candidate, so no line can carry a port from a failed attempt.
type Config = Box<dyn Fn(Ports) -> Vec<String> + Send + Sync>;

/// One `redis-server` or `valkey-server` process.
///
/// Dropping it kills the process and deletes its data directory. The process is also killed when
/// the test process exits, however it exits.
pub struct Server {
    running: Mutex<Option<Running>>,
    binary: PathBuf,
    ports: Ports,
    dir: TempDir,
}

struct Running {
    pid: Pid,
    _process: Watched,
}

impl Server {
    /// Start a process on a free port, retrying on fresh ports while the chosen one is taken.
    pub(crate) async fn start(
        config: impl Fn(Ports) -> Vec<String> + Send + Sync + 'static,
    ) -> Result<Self, Error> {
        let candidates = std::iter::repeat_with(|| Ports {
            client: ports::candidate(),
            bus: ports::candidate(),
        })
        .filter(|ports| ports.client != ports.bus);
        Self::start_on(Box::new(config), candidates).await
    }

    async fn start_on(
        config: Config,
        candidates: impl IntoIterator<Item = Ports>,
    ) -> Result<Self, Error> {
        let binary = binary::server()?;
        let dir = tempfile::Builder::new()
            .prefix("apollo-redis-test-")
            .tempdir()?;
        for ports in candidates.into_iter().take(ports::ATTEMPTS) {
            write_config(dir.path(), ports, &config)?;
            match spawn(&binary, dir.path(), ports).await {
                Ok(running) => {
                    return Ok(Self {
                        running: Mutex::new(Some(running)),
                        binary,
                        ports,
                        dir,
                    });
                }
                Err(StartError::AddressInUse) => continue,
                Err(StartError::Failed(err)) => return Err(err),
            }
        }
        Err(Error::Startup(format!(
            "every port tried was in use ({} attempts)",
            ports::ATTEMPTS
        )))
    }

    /// The port the server listens on, on `127.0.0.1`.
    pub fn port(&self) -> u16 {
        self.ports.client
    }

    /// A `redis://` URL for the server.
    pub fn url(&self) -> String {
        format!("redis://127.0.0.1:{}", self.port())
    }

    /// The process id, while the process is running.
    pub fn pid(&self) -> Option<u32> {
        self.running()
            .as_ref()
            .and_then(|running| u32::try_from(running.pid.as_raw()).ok())
    }

    /// Stop the process with `SIGSTOP` until [`Server::thaw`]. The kernel still accepts TCP
    /// connections to it, but nothing is answered: a peer that is up but unresponsive.
    ///
    /// # Errors
    /// Fails when the process is not running.
    pub fn freeze(&self) -> Result<(), Error> {
        self.signal(Signal::SIGSTOP)
    }

    /// Resume a process stopped by [`Server::freeze`].
    ///
    /// # Errors
    /// Fails when the process is not running.
    pub fn thaw(&self) -> Result<(), Error> {
        self.signal(Signal::SIGCONT)
    }

    /// Kill the process with `SIGKILL`. Open connections are reset and new ones are refused until
    /// [`Server::restart`].
    pub fn kill(&self) {
        self.running().take();
        resp::forget(self.port());
    }

    /// Kill the process if it is running, then start it again on the same port and data
    /// directory. Returns once the server answers.
    ///
    /// # Errors
    /// Fails when another process took the port while the server was down, or the server does
    /// not start.
    pub async fn restart(&self) -> Result<(), Error> {
        self.kill();
        let running = match spawn(&self.binary, self.dir.path(), self.ports).await {
            Ok(running) => running,
            Err(StartError::AddressInUse) => {
                return Err(Error::Startup(format!(
                    "port {} was taken while the server was down",
                    self.port()
                )));
            }
            Err(StartError::Failed(err)) => return Err(err),
        };
        *self.running() = Some(running);
        Ok(())
    }

    /// Run `CLIENT PAUSE <pause> ALL`. The server keeps accepting connections and replicating,
    /// but holds every client command, including `CLIENT UNPAUSE`, until the pause expires.
    ///
    /// # Errors
    /// Fails when the server does not accept the command.
    pub async fn client_pause(&self, pause: Duration) -> Result<(), Error> {
        let millis = pause.as_millis().to_string();
        resp::command(self.port(), &["CLIENT", "PAUSE", &millis, "ALL"]).await?;
        Ok(())
    }

    /// Connections the server has accepted since it started, including the harness's own.
    /// A count that keeps rising faster than a client's pool size shows the client reconnecting
    /// or rebuilding its pool.
    ///
    /// # Errors
    /// Fails when the server does not answer.
    pub async fn connections_received(&self) -> Result<u64, Error> {
        let info = resp::info(self.port(), "stats").await?;
        parse_count(resp::info_field(&info, "total_connections_received"))
    }

    /// How many times the server has run `command`, such as `"get"`, since it started. Shows
    /// which node served a client's reads.
    ///
    /// # Errors
    /// Fails when the server does not answer.
    pub async fn calls(&self, command: &str) -> Result<u64, Error> {
        let info = resp::info(self.port(), "commandstats").await?;
        let field = format!("cmdstat_{}", command.to_ascii_lowercase());
        let Some(stats) = resp::info_field(&info, &field) else {
            return Ok(0);
        };
        parse_count(
            stats
                .split(',')
                .find_map(|stat| stat.strip_prefix("calls=")),
        )
    }

    fn running(&self) -> MutexGuard<'_, Option<Running>> {
        self.running.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn signal(&self, signal: Signal) -> Result<(), Error> {
        let pid = self.running().as_ref().map(|running| running.pid);
        let pid = pid.ok_or_else(|| {
            Error::Command(format!("server on port {} is not running", self.port()))
        })?;
        kill(pid, signal).map_err(|err| Error::Command(format!("{signal} to {pid}: {err}")))
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.kill();
    }
}

fn write_config(dir: &Path, ports: Ports, config: &Config) -> Result<(), Error> {
    let mut lines = vec![
        "bind 127.0.0.1".to_owned(),
        format!("port {}", ports.client),
        format!("dir {}", dir.display()),
        format!("pidfile {}", pid_path(dir).display()),
        // Log to stdout, which goes to the process's output log.
        "logfile \"\"".to_owned(),
        "daemonize no".to_owned(),
        "protected-mode no".to_owned(),
        "save \"\"".to_owned(),
        "appendonly no".to_owned(),
    ];
    lines.extend(config(ports));
    std::fs::write(config_path(dir), lines.join("\n") + "\n")?;
    Ok(())
}

async fn spawn(binary: &Path, dir: &Path, ports: Ports) -> Result<Running, StartError> {
    let pid_file = pid_path(dir);
    // A pid file left by the previous run would identify a dead process.
    let _ = std::fs::remove_file(&pid_file);
    let args = [config_path(dir)];
    let log = dir.join("output.log");
    let (process, pid) =
        Watched::start(binary, args, &log, || owner_of(&pid_file, ports.client)).await?;
    Ok(Running {
        pid,
        _process: process,
    })
}

/// The pid of our server once it answers on `port`. Another process answering on the port is
/// never ours: its reported pid differs from the one our server wrote to `pid_file`.
async fn owner_of(pid_file: &Path, port: u16) -> Option<Pid> {
    let pid: i32 = std::fs::read_to_string(pid_file)
        .ok()?
        .trim()
        .parse()
        .ok()?;
    let info = resp::info(port, "server").await.ok()?;
    let reported: i32 = resp::info_field(&info, "process_id")?.parse().ok()?;
    (reported == pid).then(|| Pid::from_raw(pid))
}

fn config_path(dir: &Path) -> PathBuf {
    dir.join("server.conf")
}

fn pid_path(dir: &Path) -> PathBuf {
    dir.join("server.pid")
}

fn parse_count(value: Option<&str>) -> Result<u64, Error> {
    value
        .and_then(|value| value.parse().ok())
        .ok_or_else(|| Error::Command(format!("unexpected INFO value {value:?}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn standalone() -> Config {
        Box::new(|_| Vec::new())
    }

    #[tokio::test]
    async fn a_taken_port_is_retried_with_a_fresh_config() {
        let other = Server::start(|_| Vec::new()).await.unwrap();
        let taken = other.ports;
        let free = Ports {
            client: ports::candidate(),
            bus: ports::candidate(),
        };

        let server = Server::start_on(standalone(), [taken, free]).await.unwrap();

        assert_eq!(server.ports, free);
        assert_ne!(server.pid(), other.pid());
        let written = std::fs::read_to_string(config_path(server.dir.path())).unwrap();
        assert!(
            written.contains(&format!("port {}", free.client)),
            "{written}"
        );
    }

    #[tokio::test]
    async fn a_server_we_did_not_start_is_never_treated_as_ours() {
        let other = Server::start(|_| Vec::new()).await.unwrap();

        let result = Server::start_on(standalone(), [other.ports]).await;

        assert!(
            matches!(&result, Err(Error::Startup(message)) if message.contains("in use")),
            "{:?}",
            result.map(|server| server.port())
        );
    }
}
