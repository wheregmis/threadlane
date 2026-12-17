//! `threadlane-hub`: run the always-on node of one space.
//!
//! ```text
//! threadlane-hub [--data-dir DIR] [run|check|worker-join|worker-run|worker-key|worker <address> <hub-public-key>]
//! threadlane-hub [--home DIR] service|space-list|space-new <name>|space-adopt <dir> [<name>]
//! threadlane-hub --version
//! ```
//!
//! The data directory defaults to `$THREADLANE_HUB_DIR`, then `./.threadlane-dev/hub`.
//! `run` serves the client interface on `<data dir>/hub.sock` and runs the
//! hub's roles until Ctrl-C or SIGTERM; `check` checks the database and exits.
//!
//! `service` runs every space registered in the service's home (default
//! `$THREADLANE_HOME`, then the platform's data directory) in one process
//! (docs/one-hub-per-machine.md). `space-new` makes a space there,
//! `space-adopt` registers an existing hub directory in place, and
//! `space-list` lists them.
//! `--version` prints `threadlane-hub <version> <commit>`, which the desktop
//! app reads to tell whether the hub binary it launches is current.

use std::os::unix::process::CommandExt as _;
use std::path::PathBuf;

use anyhow::{Context, bail};
use threadlane_hub::config::{DataDir, HubConfig};
use threadlane_hub::service::{Home, Registry, adopt_space, new_space};
use threadlane_hub::{Hub, Service, init_logging};

const USAGE: &str = "usage: threadlane-hub [--data-dir DIR] [run|check|worker-key|worker <address> <hub-public-key>]\n       threadlane-hub [--home DIR] service|space-list|space-new <name>|space-adopt <dir> [<name>]\n       threadlane-hub --version";

#[derive(Debug, PartialEq, Eq)]
enum Command {
    Run,
    Check,
    WorkerKey,
    WorkerJoin,
    WorkerRun,
    Worker {
        address: std::net::SocketAddr,
        key: String,
    },
    Service,
    SpaceList,
    SpaceNew {
        name: String,
    },
    SpaceAdopt {
        dir: PathBuf,
        name: Option<String>,
    },
}

impl Command {
    /// Whether the command works on the service's home rather than one hub
    /// directory.
    fn uses_home(&self) -> bool {
        matches!(
            self,
            Self::Service | Self::SpaceList | Self::SpaceNew { .. } | Self::SpaceAdopt { .. }
        )
    }
}

struct Args {
    data_dir: DataDir,
    home: Option<PathBuf>,
    command: Command,
}

fn parse_args() -> anyhow::Result<Args> {
    let mut data_dir = std::env::var_os("THREADLANE_HUB_DIR").map(PathBuf::from);
    let mut home = None;
    let mut command = Command::Run;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--data-dir" => {
                data_dir = Some(args.next().context("--data-dir needs a path")?.into());
            }
            "--home" => {
                home = Some(args.next().context("--home needs a path")?.into());
            }
            "service" => command = Command::Service,
            "space-list" => command = Command::SpaceList,
            "space-new" => {
                command = Command::SpaceNew {
                    name: args.next().context("space-new requires a name")?,
                }
            }
            "space-adopt" => {
                let dir = args.next().context("space-adopt requires a directory")?;
                command = Command::SpaceAdopt {
                    dir: dir.into(),
                    name: args.next(),
                }
            }
            "run" => command = Command::Run,
            "check" => command = Command::Check,
            "worker-key" => command = Command::WorkerKey,
            "worker-join" => command = Command::WorkerJoin,
            "worker-run" => command = Command::WorkerRun,
            "worker" => {
                command = Command::Worker {
                    address: args.next().context("worker requires address")?.parse()?,
                    key: args
                        .next()
                        .context("worker requires the pinned hub public key")?,
                }
            }
            "--version" => {
                let build = threadlane_hub::build();
                println!("threadlane-hub {} {}", build.version, build.commit);
                std::process::exit(0);
            }
            "-h" | "--help" => {
                println!("{USAGE}");
                std::process::exit(0);
            }
            other => bail!("unknown argument {other:?}\n{USAGE}"),
        }
    }
    let data_dir = data_dir.unwrap_or_else(|| PathBuf::from(".threadlane-dev/hub"));
    Ok(Args {
        data_dir: DataDir::new(data_dir),
        home,
        command,
    })
}

/// Completes on Ctrl-C or SIGTERM, so a service manager's stop releases
/// leases as Ctrl-C does.
async fn shutdown_signal() {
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
    .context("The update was installed, but the hub could not restart")
}

async fn run_home(home: Home, command: Command) -> anyhow::Result<()> {
    match command {
        Command::SpaceList => {
            for space in Registry::load(&home)?.spaces {
                println!(
                    "{}\t{}",
                    space.name,
                    home.space_dir(&space).root().display()
                );
            }
            Ok(())
        }
        Command::SpaceNew { name } => {
            let space = new_space(&home, &name)?;
            println!(
                "Made the space {:?} in {}. Restart the service to start it.",
                space.name,
                home.space_dir(&space).root().display()
            );
            Ok(())
        }
        Command::SpaceAdopt { dir, name } => {
            let adopted = adopt_space(&home, &dir, name.as_deref())?;
            println!(
                "Adopted {} as the space {:?}. Restart the service to start it.",
                adopted.space.path.display(),
                adopted.space.name
            );
            for table in adopted.overridden {
                println!(
                    "Its [{table}] settings differ from {}, so it now uses the machine's.",
                    home.machine_config().display()
                );
            }
            Ok(())
        }
        Command::Service => {
            let machine = HubConfig::load_machine(&home.machine_config())?;
            init_logging(&machine.log)?;
            let service = Service::open(&home)?;
            tracing::info!(
                home = %home.root().display(),
                spaces = ?service.space_names(),
                "service starting"
            );
            if let Some(executable) = service.run_updatable(shutdown_signal()).await? {
                return Err(restart_into(executable));
            }
            Ok(())
        }
        _ => unreachable!("not a home command"),
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let Args {
        data_dir,
        home,
        command,
    } = parse_args()?;
    if command.uses_home() {
        let home = match home {
            Some(root) => Home::new(root),
            None => Home::from_env()?,
        };
        return run_home(home, command).await;
    }
    if command == Command::WorkerKey {
        return threadlane_hub::remote_runner::print_key(&data_dir);
    }
    let config = HubConfig::load(data_dir.root())?;
    init_logging(&config.log)?;
    if let Command::Worker { address, key } = &command {
        return threadlane_hub::remote_runner::run(&data_dir, &config, *address, key).await;
    }
    if command == Command::WorkerJoin {
        return threadlane_hub::remote_runner::enroll(&data_dir, &config).await;
    }
    if command == Command::WorkerRun {
        return threadlane_hub::remote_runner::run_saved(&data_dir, &config).await;
    }
    if command == Command::Check {
        let hub = Hub::open(data_dir, config).await?;
        return hub.check().await;
    }
    // One hub directory runs as a service holding just that space.
    let service = Service::single(data_dir, config);
    if let Some(executable) = service.run_updatable(shutdown_signal()).await? {
        return Err(restart_into(executable));
    }
    Ok(())
}
