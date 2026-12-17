//! What the `threadlane` command runs for `threadlane hub …`, and the old
//! `threadlane-hub` command line it still accepts
//! (docs/one-hub-per-machine.md §3, §8 phase 2).
//!
//! ```text
//! threadlane-hub [--data-dir DIR] [run|check|worker-join|worker-run|worker-key|worker <address> <hub-public-key>]
//! threadlane-hub --version
//! ```
//!
//! The old data directory defaults to `$THREADLANE_HUB_DIR`, then
//! `./.threadlane-dev/hub`. `run` runs a service whose only space is that
//! directory, until Ctrl-C or SIGTERM; `check` checks its database and exits.
//! `--version` prints `threadlane-hub <version> <commit>`, which the desktop
//! app reads to tell whether the hub binary it launches is current.

use std::fs::OpenOptions;
use std::os::unix::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, bail};

use crate::config::{DataDir, HubConfig};
use crate::service::{Home, Service, running_service};
use crate::{Hub, init_logging};

/// The usage line of the old command.
pub const LEGACY_USAGE: &str = "usage: threadlane-hub [--data-dir DIR] [run|check|worker-key|worker-join|worker-run|worker <address> <hub-public-key>]\n       threadlane-hub --version\n\nThese commands are kept for older scripts. See `threadlane hub --help`.";

/// A command of the old `threadlane-hub` binary.
#[derive(Debug, PartialEq, Eq)]
pub enum LegacyCommand {
    Run,
    Check,
    WorkerKey,
    WorkerJoin,
    WorkerRun,
    Worker {
        address: std::net::SocketAddr,
        key: String,
    },
    /// Runs the service of `$THREADLANE_HOME`: how the desktop app starts it
    /// with the hub program it bundles.
    Service,
    Version,
    Help,
}

impl LegacyCommand {
    /// The `threadlane` command that does the same, for the note printed
    /// when an old command is used.
    #[must_use]
    pub fn replacement(&self) -> Option<&'static str> {
        match self {
            Self::Run => Some("threadlane hub start (after threadlane space adopt DIR)"),
            Self::Check => Some("threadlane hub check"),
            Self::WorkerJoin | Self::WorkerRun | Self::Worker { .. } => {
                Some("threadlane worker join CODE")
            }
            Self::WorkerKey | Self::Service | Self::Version | Self::Help => None,
        }
    }
}

/// An old command and the directory it works on.
#[derive(Debug, PartialEq, Eq)]
pub struct LegacyArgs {
    pub data_dir: PathBuf,
    pub command: LegacyCommand,
}

/// Parses the old command line, without the program name.
///
/// # Errors
///
/// An unknown argument or a missing value.
pub fn parse_legacy(
    args: impl IntoIterator<Item = String>,
    env_dir: Option<PathBuf>,
) -> anyhow::Result<LegacyArgs> {
    let mut data_dir = env_dir;
    let mut command = LegacyCommand::Run;
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--data-dir" => {
                data_dir = Some(args.next().context("--data-dir needs a path")?.into());
            }
            "run" => command = LegacyCommand::Run,
            "check" => command = LegacyCommand::Check,
            "worker-key" => command = LegacyCommand::WorkerKey,
            "worker-join" => command = LegacyCommand::WorkerJoin,
            "worker-run" => command = LegacyCommand::WorkerRun,
            "worker" => {
                command = LegacyCommand::Worker {
                    address: args.next().context("worker requires address")?.parse()?,
                    key: args
                        .next()
                        .context("worker requires the pinned hub public key")?,
                }
            }
            "service" => return Ok(LegacyArgs::only(LegacyCommand::Service)),
            "--version" => return Ok(LegacyArgs::only(LegacyCommand::Version)),
            "-h" | "--help" => return Ok(LegacyArgs::only(LegacyCommand::Help)),
            other => bail!("unknown argument {other:?}\n{LEGACY_USAGE}"),
        }
    }
    Ok(LegacyArgs {
        data_dir: data_dir.unwrap_or_else(|| PathBuf::from(".threadlane-dev/hub")),
        command,
    })
}

impl LegacyArgs {
    fn only(command: LegacyCommand) -> Self {
        Self {
            data_dir: PathBuf::new(),
            command,
        }
    }
}

/// Runs an old `threadlane-hub` command line, without the program name.
///
/// # Errors
///
/// Whatever the command fails with.
pub async fn run_legacy(args: Vec<String>) -> anyhow::Result<()> {
    let LegacyArgs { data_dir, command } = parse_legacy(
        args,
        std::env::var_os("THREADLANE_HUB_DIR").map(PathBuf::from),
    )?;
    let data_dir = DataDir::new(data_dir);
    match command {
        LegacyCommand::Version => {
            let build = crate::build();
            println!("threadlane-hub {} {}", build.version, build.commit);
            return Ok(());
        }
        LegacyCommand::Help => {
            println!("{LEGACY_USAGE}");
            return Ok(());
        }
        LegacyCommand::WorkerKey => return crate::remote_runner::print_key(&data_dir),
        LegacyCommand::Service => return run_service(&Home::from_env()?).await,
        _ => {}
    }
    let config = HubConfig::load(data_dir.root())?;
    init_logging(&config.log)?;
    match command {
        LegacyCommand::Worker { address, key } => {
            crate::remote_runner::run(&data_dir, &config, address, &key).await
        }
        LegacyCommand::WorkerJoin => crate::remote_runner::enroll(&data_dir, &config).await,
        LegacyCommand::WorkerRun => crate::remote_runner::run_saved(&data_dir, &config).await,
        LegacyCommand::Check => Hub::open(data_dir, config).await?.check().await,
        _ => {
            // One hub directory runs as a service holding just that space.
            let service = Service::single(data_dir, config);
            match service.run_updatable(shutdown_signal()).await? {
                Some(executable) => Err(restart_into(executable)),
                None => Ok(()),
            }
        }
    }
}

/// Runs the service of `home` in the foreground: `threadlane hub run`.
///
/// # Errors
///
/// Another service runs from `home`, or its files can't be read.
pub async fn run_service(home: &Home) -> anyhow::Result<()> {
    let machine = HubConfig::load_machine(&home.machine_config())?;
    init_logging(&machine.log)?;
    let service = Service::open(home)?;
    tracing::info!(
        home = %home.root().display(),
        spaces = ?service.space_names(),
        "service starting"
    );
    match service.run_updatable(shutdown_signal()).await? {
        Some(executable) => Err(restart_into(executable)),
        None => Ok(()),
    }
}

/// Completes on Ctrl-C or SIGTERM, so a service manager's stop releases
/// leases as Ctrl-C does.
pub async fn shutdown_signal() {
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut terminate) => {
                terminate.recv().await;
            }
            Err(error) => {
                tracing::error!(%error, "cannot listen for SIGTERM");
                std::future::pending::<()>().await;
            }
        }
    };
    tokio::select! {
        result = tokio::signal::ctrl_c() => {
            if let Err(error) = result {
                tracing::error!(%error, "cannot listen for shutdown; stopping");
            }
        }
        () = terminate => {}
    }
}

/// Replaces this process with the updated executable, with the same arguments.
fn restart_into(executable: PathBuf) -> anyhow::Error {
    anyhow::Error::from(
        std::process::Command::new(executable)
            .args(std::env::args_os().skip(1))
            .exec(),
    )
    .context("The update was installed, but the service could not restart")
}

/// Checks the database of each registered space, or only of `only`:
/// `threadlane hub check`. Returns the names checked.
///
/// # Errors
///
/// The service is running (it holds the databases), no such space, or a
/// check fails.
pub async fn check_spaces(home: &Home, only: Option<&str>) -> anyhow::Result<Vec<String>> {
    anyhow::ensure!(
        running_service(home)?.is_none(),
        "the service is running and holds the spaces' databases; stop it with `threadlane hub stop` first"
    );
    let registry = crate::service::Registry::load(home)?;
    if let Some(name) = only {
        anyhow::ensure!(registry.find(name).is_some(), "no space is called {name:?}");
    }
    let mut checked = Vec::new();
    for space in registry
        .spaces
        .iter()
        .filter(|space| only.is_none_or(|name| space.name == name))
    {
        let dir = home.space_dir(space);
        let config = HubConfig::load_layered(&home.machine_config(), dir.root())?;
        let hub = Hub::open(dir, config)
            .await
            .with_context(|| format!("opening the space {:?}", space.name))?;
        hub.check()
            .await
            .with_context(|| format!("checking the space {:?}", space.name))?;
        checked.push(space.name.clone());
    }
    Ok(checked)
}

/// The service's log when it runs in the background, under its home.
pub const SERVICE_LOG_FILE: &str = "service.log";

/// How long `start` waits for a new service to take its lock.
const START_WAIT: Duration = Duration::from_secs(10);
/// How long `stop` waits for a service to stop every space.
const STOP_WAIT: Duration = Duration::from_secs(60);

/// What [`start_service`] found or did.
#[derive(Debug, PartialEq, Eq)]
pub enum Started {
    AlreadyRunning(u32),
    Started(u32),
}

/// Starts the service of `home` in the background, as `program args`, with
/// its output appended to `service.log`, unless one is running already.
///
/// # Errors
///
/// The program can't be started, or it exits before taking the lock.
pub fn start_service(home: &Home, program: &Path, args: &[&str]) -> anyhow::Result<Started> {
    if let Some(pid) = running_service(home)? {
        return Ok(Started::AlreadyRunning(pid));
    }
    std::fs::create_dir_all(home.root())
        .with_context(|| format!("creating {}", home.root().display()))?;
    let log_path = home.root().join(SERVICE_LOG_FILE);
    let log = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
        .with_context(|| format!("opening {}", log_path.display()))?;
    let mut child = std::process::Command::new(program)
        .args(args)
        .env("THREADLANE_HOME", home.root())
        .stdin(std::process::Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log)
        // Its own process group, so the terminal's Ctrl-C doesn't reach it.
        .process_group(0)
        .spawn()
        .with_context(|| format!("starting {}", program.display()))?;
    let deadline = std::time::Instant::now() + START_WAIT;
    loop {
        if let Some(pid) = running_service(home)? {
            return Ok(Started::Started(pid));
        }
        if let Some(status) = child.try_wait()? {
            bail!(
                "the service stopped at once ({status}); see {}",
                log_path.display()
            );
        }
        if std::time::Instant::now() >= deadline {
            bail!(
                "the service did not start within {}s; see {}",
                START_WAIT.as_secs(),
                log_path.display()
            );
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Stops the service of `home` with SIGTERM, so every space releases its
/// leases, and waits for it. Returns its pid, or `None` if none ran.
///
/// # Errors
///
/// The signal can't be sent, or the service doesn't stop in time.
pub fn stop_service(home: &Home) -> anyhow::Result<Option<u32>> {
    let Some(pid) = running_service(home)? else {
        return Ok(None);
    };
    anyhow::ensure!(
        pid != 0,
        "a service holds {} but did not record its process id",
        home.lock().display()
    );
    let sent = std::process::Command::new("kill")
        .args(["-TERM", &pid.to_string()])
        .status()
        .context("running kill")?;
    anyhow::ensure!(sent.success(), "could not signal the service ({pid})");
    let deadline = std::time::Instant::now() + STOP_WAIT;
    while running_service(home)?.is_some() {
        anyhow::ensure!(
            std::time::Instant::now() < deadline,
            "the service ({pid}) is still stopping after {}s",
            STOP_WAIT.as_secs()
        );
        std::thread::sleep(Duration::from_millis(200));
    }
    Ok(Some(pid))
}

/// The service manager that keeps the service running across reboots.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Manager {
    Launchd,
    Systemd,
}

/// The label of the launchd agent and the name of the systemd user unit.
pub const SERVICE_LABEL: &str = "dev.threadlane.hub";

impl Manager {
    /// launchd on macOS, systemd elsewhere.
    #[must_use]
    pub fn for_this_platform() -> Self {
        if cfg!(target_os = "macos") {
            Self::Launchd
        } else {
            Self::Systemd
        }
    }

    /// Where the unit file goes, given the user's home directory.
    #[must_use]
    pub fn unit_path(self, user_home: &Path) -> PathBuf {
        match self {
            Self::Launchd => user_home.join(format!("Library/LaunchAgents/{SERVICE_LABEL}.plist")),
            Self::Systemd => user_home.join(".config/systemd/user/threadlane.service"),
        }
    }

    /// The unit file that runs `program hub run` for `home` and restarts it
    /// when it fails.
    #[must_use]
    pub fn unit(self, home: &Home, program: &Path) -> String {
        let program = program.display();
        let root = home.root().display();
        match self {
            Self::Launchd => format!(
                r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>{SERVICE_LABEL}</string>
  <key>ProgramArguments</key>
  <array><string>{program}</string><string>hub</string><string>run</string></array>
  <key>EnvironmentVariables</key>
  <dict><key>THREADLANE_HOME</key><string>{root}</string></dict>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><dict><key>SuccessfulExit</key><false/></dict>
  <key>StandardOutPath</key><string>{root}/{SERVICE_LOG_FILE}</string>
  <key>StandardErrorPath</key><string>{root}/{SERVICE_LOG_FILE}</string>
</dict>
</plist>
"#
            ),
            Self::Systemd => format!(
                "[Unit]\nDescription=Threadlane on this computer\n\n[Service]\nEnvironment=THREADLANE_HOME={root}\nExecStart={program} hub run\nRestart=on-failure\nRestartSec=5\nKillSignal=SIGTERM\nTimeoutStopSec=60\n\n[Install]\nWantedBy=default.target\n"
            ),
        }
    }

    /// The commands that load and unload the unit.
    #[must_use]
    pub fn commands(self, unit: &Path, install: bool) -> Vec<Vec<String>> {
        let unit = unit.display().to_string();
        match (self, install) {
            (Self::Launchd, true) => {
                vec![vec!["launchctl".into(), "load".into(), "-w".into(), unit]]
            }
            (Self::Launchd, false) => {
                vec![vec!["launchctl".into(), "unload".into(), "-w".into(), unit]]
            }
            (Self::Systemd, true) => vec![
                vec!["systemctl".into(), "--user".into(), "daemon-reload".into()],
                vec![
                    "systemctl".into(),
                    "--user".into(),
                    "enable".into(),
                    "--now".into(),
                    "threadlane.service".into(),
                ],
            ],
            (Self::Systemd, false) => vec![vec![
                "systemctl".into(),
                "--user".into(),
                "disable".into(),
                "--now".into(),
                "threadlane.service".into(),
            ]],
        }
    }
}

/// Writes the unit and loads it, so the service starts now and after every
/// reboot. A service already running is stopped first, so the manager owns
/// the one that runs.
///
/// # Errors
///
/// The file can't be written, or the manager refuses it.
pub fn install_service(home: &Home, program: &Path, user_home: &Path) -> anyhow::Result<PathBuf> {
    let manager = Manager::for_this_platform();
    let path = manager.unit_path(user_home);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("creating {}", parent.display()))?;
    }
    std::fs::create_dir_all(home.root())
        .with_context(|| format!("creating {}", home.root().display()))?;
    std::fs::write(&path, manager.unit(home, program))
        .with_context(|| format!("writing {}", path.display()))?;
    stop_service(home)?;
    for command in manager.commands(&path, true) {
        run_manager(&command)?;
    }
    Ok(path)
}

/// Unloads the unit and deletes it. The service stops.
///
/// # Errors
///
/// The manager refuses, or the file can't be deleted.
pub fn uninstall_service(user_home: &Path) -> anyhow::Result<Option<PathBuf>> {
    let manager = Manager::for_this_platform();
    let path = manager.unit_path(user_home);
    if !path.exists() {
        return Ok(None);
    }
    for command in manager.commands(&path, false) {
        run_manager(&command)?;
    }
    std::fs::remove_file(&path).with_context(|| format!("deleting {}", path.display()))?;
    if manager == Manager::Systemd {
        let _ = run_manager(&["systemctl".into(), "--user".into(), "daemon-reload".into()]);
    }
    Ok(Some(path))
}

fn run_manager(command: &[String]) -> anyhow::Result<()> {
    let (program, args) = command.split_first().context("empty command")?;
    let status = std::process::Command::new(program)
        .args(args)
        .status()
        .with_context(|| format!("running {}", command.join(" ")))?;
    anyhow::ensure!(status.success(), "{} failed ({status})", command.join(" "));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> LegacyCommand {
        parse_legacy(args.iter().map(|arg| (*arg).to_owned()), None)
            .unwrap()
            .command
    }

    #[test]
    fn every_old_subcommand_still_parses() {
        assert_eq!(parse(&[]), LegacyCommand::Run);
        assert_eq!(parse(&["run"]), LegacyCommand::Run);
        assert_eq!(parse(&["check"]), LegacyCommand::Check);
        assert_eq!(parse(&["worker-key"]), LegacyCommand::WorkerKey);
        assert_eq!(parse(&["worker-join"]), LegacyCommand::WorkerJoin);
        assert_eq!(parse(&["worker-run"]), LegacyCommand::WorkerRun);
        assert_eq!(
            parse(&["worker", "127.0.0.1:4000", "abc"]),
            LegacyCommand::Worker {
                address: "127.0.0.1:4000".parse().unwrap(),
                key: "abc".into()
            }
        );
        assert_eq!(parse(&["--version"]), LegacyCommand::Version);
        assert_eq!(parse(&["service"]), LegacyCommand::Service);
        let args = parse_legacy(
            ["--data-dir", "/tmp/x", "check"].map(str::to_owned),
            Some("/env".into()),
        )
        .unwrap();
        assert_eq!(args.data_dir, PathBuf::from("/tmp/x"));
        let args = parse_legacy(Vec::new(), Some("/env".into())).unwrap();
        assert_eq!(args.data_dir, PathBuf::from("/env"));
        assert!(parse_legacy(["space-new".to_owned()], None).is_err());
    }

    #[test]
    fn the_units_run_the_service_from_its_home_and_restart_it() {
        let home = Home::new("/data/threadlane");
        let program = Path::new("/usr/local/bin/threadlane");
        let systemd = Manager::Systemd.unit(&home, program);
        assert!(systemd.contains("ExecStart=/usr/local/bin/threadlane hub run"));
        assert!(systemd.contains("Environment=THREADLANE_HOME=/data/threadlane"));
        assert!(systemd.contains("Restart=on-failure"));
        let launchd = Manager::Launchd.unit(&home, program);
        assert!(launchd.contains(
            "<string>/usr/local/bin/threadlane</string><string>hub</string><string>run</string>"
        ));
        assert!(launchd.contains(SERVICE_LABEL));
        assert_eq!(
            Manager::Systemd.unit_path(Path::new("/home/me")),
            PathBuf::from("/home/me/.config/systemd/user/threadlane.service")
        );
    }

    #[test]
    fn start_reports_a_service_that_runs_already_and_stop_one_that_does_not() {
        let dir = tempfile::tempdir().unwrap();
        let home = Home::new(dir.path());
        assert_eq!(stop_service(&home).unwrap(), None);
        let _service = Service::open(&home).unwrap();
        assert_eq!(
            start_service(&home, Path::new("/nonexistent"), &[]).unwrap(),
            Started::AlreadyRunning(std::process::id())
        );
    }
}
