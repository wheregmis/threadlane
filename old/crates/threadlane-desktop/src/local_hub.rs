//! Hubs of the spaces this app created. A space made here is a folder under
//! the client's `spaces/`; the app registers it with this computer's one
//! Threadlane service and starts the service, so a new space works at once
//! and comes back after a restart of the computer
//! (docs/one-hub-per-machine.md §8 phase 4).
//!
//! The app keeps the service on its own build: it launches the hub program
//! bundled with it, and on start restarts a service, or a hub of the older
//! one-hub-per-space kind that it launched, that runs an older build. Such
//! an older hub moves into the service when it is restarted.

use std::fs;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use threadlane_client::{PairedHub, Reach};
use threadlane_core::client::HubBuild;
use threadlane_hub::cli::{start_service, stop_service};
use threadlane_hub::service::{Home, running_service, serve_folder};
use threadlane_updater::cli;

const HUB: &str = "threadlane-hub";

/// How long a hub gets to stop its runs and exit before a restart gives up.
const STOP_WITHIN: Duration = Duration::from_secs(120);

/// This app's build, which the hubs it launches should run.
pub(crate) fn app_build() -> HubBuild {
    HubBuild {
        version: env!("CARGO_PKG_VERSION").to_owned(),
        commit: env!("THREADLANE_BUILD_COMMIT").to_owned(),
    }
}

/// How a hub's build stands against the app's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Standing {
    Current,
    /// Older, or the same version from another commit: the app's replaces it.
    Behind,
    /// A newer release: replacing it would downgrade its database.
    Ahead,
}

pub(crate) fn standing(app: &HubBuild, hub: Option<&HubBuild>) -> Standing {
    // A hub that reports no build predates build reports.
    let Some(hub) = hub else {
        return Standing::Behind;
    };
    let parse = |version: &str| semver::Version::parse(version).ok();
    match (parse(&hub.version), parse(&app.version)) {
        (Some(hub_version), Some(app_version)) => match hub_version.cmp_precedence(&app_version) {
            std::cmp::Ordering::Greater => Standing::Ahead,
            std::cmp::Ordering::Less => Standing::Behind,
            std::cmp::Ordering::Equal if hub.commit == app.commit => Standing::Current,
            std::cmp::Ordering::Equal => Standing::Behind,
        },
        _ if hub == app => Standing::Current,
        _ => Standing::Behind,
    }
}

/// What the app does about a running hub's build.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Plan {
    Keep,
    /// Stop it and start it again on the app's build.
    Restart,
    /// Leave it running and tell the user.
    Notice(String),
}

/// `ours`: the app started this hub, in a space folder it made.
pub(crate) fn plan(name: &str, app: &HubBuild, hub: Option<&HubBuild>, ours: bool) -> Plan {
    let on = hub.map_or_else(|| "an older build".to_owned(), |hub| format!("build {hub}"));
    match standing(app, hub) {
        Standing::Current => Plan::Keep,
        Standing::Behind if ours => Plan::Restart,
        Standing::Behind => Plan::Notice(format!(
            "The hub of {name} is on {on}; this app is on build {app}. This app did not start that hub, so it cannot restart it: restart it on build {app} where it runs."
        )),
        Standing::Ahead => Plan::Notice(format!(
            "The hub of {name} is on {on}, newer than this app's build {app}. Update the app."
        )),
    }
}

/// The process id of the hub serving `socket`, if it is one this app
/// launched in a space folder it made, so it may restart it. A hub you run
/// yourself, from another program or folder, is never stopped.
/// `reported`: the id the hub gave; older hubs give none, and the process
/// holding the folder's lock is asked instead.
pub(crate) fn ours(root: &Path, socket: &Path, reported: Option<u32>) -> Option<u32> {
    let data_dir = socket.parent().filter(|dir| owned(root, dir))?;
    // The service serves every space of this computer: the app restarts it.
    if let Some(pid) = reported
        && service_home()
            .ok()
            .and_then(|home| running_service(&home).ok().flatten())
            == Some(pid)
    {
        return Some(pid);
    }
    let pid = reported.or_else(|| {
        let output = Command::new("lsof")
            .arg("-t")
            .arg(data_dir.join("hub.lock"))
            .output()
            .ok()?;
        let text = String::from_utf8(output.stdout).ok()?;
        let mut holders = text.split_whitespace();
        let pid = holders.next()?.parse().ok()?;
        holders.next().is_none().then_some(pid)
    })?;
    let output = Command::new("ps")
        .args(["-ww", "-o", "command=", "-p", &pid.to_string()])
        .output()
        .ok()?;
    launched_here(root, data_dir, &String::from_utf8_lossy(&output.stdout)).then_some(pid)
}

/// Whether `command`, as `ps` shows it, is the hub [start] launches.
fn launched_here(root: &Path, data_dir: &Path, command: &str) -> bool {
    let program = root.join("bin").join(HUB);
    command.trim()
        == format!(
            "{} --data-dir {} run",
            program.display(),
            data_dir.display()
        )
}

/// Whether `data_dir` is a space folder this app made: `<root>/spaces/<name>`.
/// A hub paired from anywhere else is yours to start.
pub(crate) fn owned(root: &Path, data_dir: &Path) -> bool {
    data_dir.parent() == Some(&root.join("spaces"))
}

/// The hub program, `<root>/bin/threadlane-hub`, copied there from beside
/// this app whenever the copy is behind the app's build. It does not run from
/// inside the app, where replacing either one would break the other.
fn program(root: &Path) -> Result<PathBuf, String> {
    let installed = root.join("bin").join(HUB);
    let bundled = std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.join(HUB)))
        .filter(|bundled| bundled.is_file());
    let current = || {
        installed.is_file()
            && standing(&app_build(), built(&installed).as_ref()) != Standing::Behind
    };
    let Some(bundled) = bundled.filter(|_| !current()) else {
        return if installed.is_file() {
            Ok(installed)
        } else {
            Err("this app has no threadlane-hub beside it".to_owned())
        };
    };
    let text = |error: std::io::Error| error.to_string();
    fs::create_dir_all(root.join("bin")).map_err(text)?;
    // Renamed into place: a hub still running keeps its old file.
    let staged = root.join("bin").join(format!(".{HUB}.new"));
    fs::copy(&bundled, &staged).map_err(text)?;
    fs::rename(&staged, &installed).map_err(text)?;
    Ok(installed)
}

/// The build `program --version` reports; `None` from a hub too old to say.
fn built(program: &Path) -> Option<HubBuild> {
    let output = Command::new(program).arg("--version").output().ok()?;
    let text = String::from_utf8(output.stdout).ok()?;
    parse_version(&text).filter(|_| output.status.success())
}

/// Reads `threadlane-hub <version> <commit>`.
fn parse_version(text: &str) -> Option<HubBuild> {
    let mut words = text.split_whitespace();
    (words.next()? == HUB).then_some(())?;
    Some(HubBuild {
        version: words.next()?.to_owned(),
        commit: words.next()?.to_owned(),
    })
}

/// What [match_cli] says, one notice per CLI, and the CLIs an older
/// installer left, which App Settings offers to update ([repair_cli]).
pub(crate) type CliMatch = (Vec<Result<String, String>>, Vec<cli::Earlier>);

/// Brings each `threadlane` CLI a Threadlane installer recorded to this
/// app's build, and says, for each, what changed, why it could not, or that
/// an older installer wrote it and how to have it updated.
///
/// On macOS the source is the CLI inside this app's bundle, and the CLIs
/// are the one in `~/.local/bin` and one in each folder `install.sh`
/// listed in [cli::DIRS]. On Linux it is only the CLI beside this desktop,
/// where `install.sh` put both, brought to this build from its own signed
/// release package ([threadlane_updater::match_cli_beside_desktop]): that
/// catches it up after an update whose older updater replaced only the
/// desktop, and retries at each start until it succeeds. A CLI found
/// beside a Linux desktop is never a source for another folder: it may be
/// someone's own build.
pub(crate) fn match_cli() -> CliMatch {
    if !cfg!(target_os = "macos") {
        return match threadlane_updater::match_cli_beside_desktop() {
            Ok(Some((target, synced))) => {
                let earlier = earlier_found(&target, &synced);
                (
                    cli_notice(&target, Ok(synced)).into_iter().collect(),
                    earlier.into_iter().collect(),
                )
            }
            Ok(None) => (Vec::new(), Vec::new()),
            Err(error) => (
                vec![Err(format!(
                    "The threadlane CLI beside this app could not be synced to this app's build: {error:#}. Threadlane tries again at the next start."
                ))],
                Vec::new(),
            ),
        };
    }
    let Some(bundled) = std::env::current_exe()
        .ok()
        .and_then(|exe| bundled_cli(&exe))
    else {
        return (Vec::new(), Vec::new());
    };
    sync_clis(&bundled, &cli::installed_targets())
}

/// [match_cli] from `bundled` into each of `targets`.
pub(crate) fn sync_clis(bundled: &Path, targets: &[PathBuf]) -> CliMatch {
    let regular = fs::symlink_metadata(bundled).is_ok_and(|metadata| metadata.is_file());
    if !regular {
        return (Vec::new(), Vec::new());
    }
    let mut notices = Vec::new();
    let mut earlier = Vec::new();
    for target in targets {
        let synced = cli::sync(bundled, target).map_err(|error| format!("{error:#}"));
        if let Ok(found) = &synced {
            earlier.extend(earlier_found(target, found));
        }
        notices.extend(cli_notice(target, synced));
    }
    (notices, earlier)
}

/// The CLI at `target`, as found now, when a sync found it an older
/// installer's.
fn earlier_found(target: &Path, synced: &cli::Sync) -> Option<cli::Earlier> {
    (*synced == cli::Sync::EarlierInstall)
        .then(|| cli::earlier_install(target).ok().flatten())
        .flatten()
}

/// Updates the CLI an older installer left (`earlier`), as you asked in
/// App Settings: on macOS from this app's bundle, on Linux from this
/// build's signed release package. It is never run, and replaced only
/// while it is the very file you were asked about and is byte for byte the
/// CLI an earlier signed release published, never with an older build
/// ([cli::repair]).
pub(crate) fn repair_cli(earlier: &cli::Earlier) -> Result<String, String> {
    let target = earlier.path();
    let repaired = if cfg!(target_os = "macos") {
        let bundled = std::env::current_exe()
            .ok()
            .and_then(|exe| bundled_cli(&exe))
            .ok_or("This app has no threadlane CLI in its bundle.")?;
        let current =
            semver::Version::parse(env!("CARGO_PKG_VERSION")).map_err(|error| error.to_string())?;
        let repaired = threadlane_updater::repair_cli_from(&bundled, earlier, &current)
            .map_err(|error| format!("{error:#}"))?;
        // One in a folder you chose, which an installer from before the
        // folder list did not list, is listed now that it proved ours, so
        // later updates bring it along.
        if let (Some(home), cli::Sync::Updated { .. } | cli::Sync::Current) = (home(), &repaired) {
            keep_listed(&home, target)?;
        }
        Ok(repaired)
    } else {
        threadlane_updater::repair_cli_beside_desktop(earlier).map_err(|error| format!("{error:#}"))
    }?;
    repair_notice(target, repaired)
}

/// This user's home folder.
fn home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .filter(|home| !home.is_empty())
        .map(PathBuf::from)
}

/// Lists the folder of the CLI at `target` in [cli::DIRS] under `home`,
/// unless the app already looks there.
fn keep_listed(home: &Path, target: &Path) -> Result<(), String> {
    let listed = fs::read_to_string(home.join(cli::DIRS)).unwrap_or_default();
    if cli::targets(home, &listed)
        .iter()
        .any(|known| known == target)
    {
        return Ok(());
    }
    let dir = target.parent().ok_or("The threadlane CLI has no folder.")?;
    cli::register(home, dir).map_err(|error| format!("{error:#}"))
}

/// The CLI an older installer left in `dir`, a folder you chose in App
/// Settings because the app did not find it there: one an installer from
/// before the folder list put in a custom `THREADLANE_BIN_DIR`. It is only
/// read here, never run; [repair_cli] then checks it against the signed
/// releases as it does any other.
pub(crate) fn earlier_cli_in(dir: &Path) -> Result<cli::Earlier, String> {
    let target = dir.join(cli::CLI);
    let shown = target.display();
    if let Some(earlier) = cli::earlier_install(&target).map_err(|error| format!("{error:#}"))? {
        return Ok(earlier);
    }
    Err(
        match fs::symlink_metadata(&target).map(|metadata| metadata.file_type()) {
            Err(_) => format!("There is no threadlane CLI in {}.", dir.display()),
            Ok(kind) if kind.is_symlink() => format!(
                "{shown} is a symbolic link, so this app leaves it as it is. Update the CLI it links to the way you installed it."
            ),
            Ok(_) if dir.join(cli::RECORD).exists() => format!(
                "The threadlane CLI at {shown} was put there by a newer installer. Run install.sh with THREADLANE_BIN_DIR={} again once to have this app keep it on its build.",
                dir.display()
            ),
            Ok(_) => format!(
                "The threadlane CLI at {shown} has no threadlane-hub beside it, so it was not put there by install.sh. This app leaves it as it is."
            ),
        },
    )
}

/// What [repair_cli] did to the CLI at `target`.
fn repair_notice(target: &Path, repaired: cli::Sync) -> Result<String, String> {
    let shown = target.display();
    match repaired {
        cli::Sync::Updated { from, to } => Ok(format!(
            "Updated the threadlane CLI at {shown} from {from} to {to}. Later app updates keep it on the app's build."
        )),
        cli::Sync::Current => Ok(format!(
            "The threadlane CLI at {shown} is already on this app's build or a newer one, so it was left as it is."
        )),
        cli::Sync::Missing => Err(format!("There is no threadlane CLI at {shown}.")),
        cli::Sync::NotOurs(why) => Err(format!(
            "The threadlane CLI at {shown} was left as it is: {why}."
        )),
        cli::Sync::UnknownVersion | cli::Sync::EarlierInstall => {
            Err(format!("The threadlane CLI at {shown} was left as it is."))
        }
    }
}

/// The CLI in the macOS bundle that `exe` runs from, when `exe` is a
/// bundle's `Contents/MacOS/threadlane-desktop`.
fn bundled_cli(exe: &Path) -> Option<PathBuf> {
    let macos = exe.parent()?;
    let bundle = exe.ancestors().nth(3)?;
    let in_bundle = exe.file_name()? == "threadlane-desktop"
        && bundle.extension()? == "app"
        && macos == bundle.join("Contents/MacOS");
    in_bundle.then(|| macos.join(cli::CLI))
}

pub(crate) fn cli_notice(
    target: &Path,
    synced: Result<cli::Sync, String>,
) -> Option<Result<String, String>> {
    let shown = target.display();
    match synced {
        Ok(cli::Sync::Updated { from, to }) => Some(Ok(format!(
            "Updated the threadlane CLI at {shown} from {from} to {to}."
        ))),
        Ok(cli::Sync::EarlierInstall) => Some(Ok(format!(
            "The threadlane CLI at {shown} came from an older installer, so this app leaves it as it is. To bring it to this app's build, choose Update CLI in App Settings."
        ))),
        Ok(
            cli::Sync::Current
            | cli::Sync::UnknownVersion
            | cli::Sync::Missing
            | cli::Sync::NotOurs(_),
        ) => None,
        Err(error) => Some(Err(format!(
            "The threadlane CLI at {shown} could not be synced to this app's build: {error}."
        ))),
    }
}

/// Starts a hub for the space `name` in `data_dir`, detached from this app
/// so it keeps working after the window closes. Returns once it is spawned,
/// not once it listens.
pub(crate) fn start(root: &Path, data_dir: &Path, name: &str) -> Result<(), String> {
    let home = service_home()?;
    serve_folder(&home, data_dir, name).map_err(|error| format!("{error:#}"))?;
    ensure_service(root, &home)
}

/// This computer's Threadlane home, where the service keeps its registry.
fn service_home() -> Result<Home, String> {
    Home::from_env().map_err(|error| format!("{error:#}"))
}

/// Starts the service of `home` on the hub program beside this app, unless
/// it runs already. It picks up a newly registered space within seconds.
fn ensure_service(root: &Path, home: &Home) -> Result<(), String> {
    let program = program(root)?;
    let program = program
        .to_str()
        .ok_or_else(|| format!("{} is not a usable path", program.display()))?
        .to_owned();
    // Through a login shell: an app opened from the Dock has a bare PATH, and
    // the service must find claude, codex, git and gh as your terminal does.
    let shell = std::env::var_os("SHELL").unwrap_or_else(|| "/bin/sh".into());
    start_service(
        home,
        Path::new(&shell),
        &["-lc", "exec \"$0\" \"$@\"", &program, "service"],
    )
    .map(|_| ())
    .map_err(|error| format!("{error:#}"))
}

/// Stops the hub with process id `pid` as Ctrl-C does, so its runs stop
/// cleanly and resume as after any hub restart, then starts it again on this
/// app's build. Blocks until it answers again.
pub(crate) fn restart(root: &Path, socket: &Path, name: &str, pid: u32) -> Result<(), String> {
    let data_dir = socket.parent().ok_or("the hub has no data folder")?;
    // Before stopping it: a missing or stale program must not leave the hub
    // stopped, nor restart it on the build it already runs every launch.
    let program = program(root)?;
    replaceable(&app_build(), built(&program).as_ref())?;
    let home = service_home()?;
    let kill = |signal: &str| {
        Command::new("kill")
            .args([signal, &pid.to_string()])
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    };
    if running_service(&home).map_err(|error| format!("{error:#}"))? == Some(pid) {
        stop_service(&home).map_err(|error| format!("{error:#}"))?;
    } else if kill("-0") {
        // A hub of the older kind, alone in its folder; or the service,
        // already restarted for another space, is gone and needs nothing.
        if !kill("-INT") {
            return Err("could not ask it to stop".to_owned());
        }
        let asked = Instant::now();
        while kill("-0") {
            if asked.elapsed() > STOP_WITHIN {
                return Err(format!(
                    "it did not stop within {} s and is still running",
                    STOP_WITHIN.as_secs()
                ));
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    }
    start(root, data_dir, name)?;
    for _ in 0..50 {
        if UnixStream::connect(socket).is_ok() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    Err(format!(
        "it was started again but is not answering; see {}",
        home.root()
            .join(threadlane_hub::cli::SERVICE_LOG_FILE)
            .display()
    ))
}

/// Whether the hub program, on build `replacement`, may replace a running
/// hub: only when it is on the app's build or newer. A developer build of the
/// app beside a hub not rebuilt with it gets this refusal, not a restart loop.
fn replaceable(app: &HubBuild, replacement: Option<&HubBuild>) -> Result<(), String> {
    if standing(app, replacement) == Standing::Behind {
        let on = replacement.map_or_else(|| "an older build".to_owned(), ToString::to_string);
        return Err(format!(
            "the hub program beside this app is on {on}, not build {app}; rebuild or reinstall threadlane-hub"
        ));
    }
    Ok(())
}

/// Starts the hub of every space this app made whose hub is not answering.
pub(crate) fn start_missing(root: &Path, hubs: &[PairedHub]) {
    for hub in hubs {
        if let Reach::Socket { socket } = &hub.reach
            && let Some(data_dir) = socket.parent()
            && owned(root, data_dir)
            && UnixStream::connect(socket).is_err()
            && let Err(error) = start(root, data_dir, &hub.name)
        {
            eprintln!(
                "threadlane-desktop: could not start the hub of {}: {error}",
                hub.name
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_folder_directly_under_spaces_is_this_apps_to_start() {
        let root = Path::new("/home/a/.config/threadlane");
        assert!(owned(root, &root.join("spaces/Work")));
        assert!(!owned(root, &root.join("spaces/Work/nested")));
        assert!(!owned(root, Path::new("/srv/hub")));
    }

    fn build(version: &str, commit: &str) -> HubBuild {
        HubBuild {
            version: version.to_owned(),
            commit: commit.to_owned(),
        }
    }

    #[test]
    fn a_hub_behind_the_app_is_restarted_only_when_the_app_started_it() {
        let app = build("0.1.57", "aaaa1111");
        for hub in [
            None,
            Some(build("0.1.56", "cbe0ada0")),
            Some(build("0.1.57", "cbe0ada0")),
        ] {
            assert_eq!(plan("Work", &app, hub.as_ref(), true), Plan::Restart);
            let Plan::Notice(notice) = plan("Work", &app, hub.as_ref(), false) else {
                panic!("a hub this app did not start is never restarted");
            };
            assert!(
                notice.contains("this app is on build 0.1.57 (aaaa1111)"),
                "{notice}"
            );
            assert!(notice.contains("it cannot restart it"), "{notice}");
        }
        let old = plan("Work", &app, Some(&build("0.1.56", "cbe0ada0")), false);
        assert!(matches!(old, Plan::Notice(notice) if notice.contains("build 0.1.56 (cbe0ada0)")));
    }

    #[test]
    fn a_current_hub_is_kept_and_a_newer_one_is_never_downgraded() {
        let app = build("0.1.57", "aaaa1111");
        assert_eq!(plan("Work", &app, Some(&app), true), Plan::Keep);
        assert_eq!(plan("Work", &app, Some(&app), false), Plan::Keep);
        for ours in [true, false] {
            let newer = plan("Work", &app, Some(&build("0.1.60", "bbbb2222")), ours);
            assert!(matches!(newer, Plan::Notice(notice) if notice.contains("Update the app")));
        }
        // Numeric, not textual: 0.1.10 is newer than 0.1.9.
        assert_eq!(
            standing(&build("0.1.9", "a"), Some(&build("0.1.10", "b"))),
            Standing::Ahead
        );
    }

    #[test]
    fn only_the_hub_this_app_launches_in_its_own_space_folder_is_ours() {
        let root = Path::new("/Users/a/Library/Application Support/threadlane");
        let work = root.join("spaces/Work");
        let launched = format!(
            "{}/bin/threadlane-hub --data-dir {} run\n",
            root.display(),
            work.display()
        );
        assert!(launched_here(root, &work, &launched));
        // Run by hand from a checkout, or with other arguments.
        let by_hand = format!(
            "/src/threadlane/target/debug/threadlane-hub --data-dir {} run",
            work.display()
        );
        assert!(!launched_here(root, &work, &by_hand));
        assert!(!launched_here(
            root,
            &work,
            &launched.replace(" run", " check")
        ));
        assert!(!launched_here(root, &work, ""));
        // A folder the app did not make is never ours, whatever runs there.
        assert_eq!(ours(root, Path::new("/srv/hub/hub.sock"), Some(1)), None);
    }

    #[test]
    fn versions_compare_by_semver_precedence_with_pre_releases() {
        let app = build("0.1.57", "aaaa1111");
        // A pre-release of the next version is newer than this app.
        assert_eq!(
            standing(&app, Some(&build("0.1.58-rc.1", "bbbb2222"))),
            Standing::Ahead
        );
        assert_eq!(
            standing(&app, Some(&build("0.1.57-rc.1", "bbbb2222"))),
            Standing::Behind
        );
        // An app pre-release is older than its release, newer than an earlier rc.
        let rc = build("0.1.58-rc.2", "cccc3333");
        assert_eq!(standing(&rc, Some(&build("0.1.58", "d"))), Standing::Ahead);
        assert_eq!(
            standing(&rc, Some(&build("0.1.58-rc.1", "d"))),
            Standing::Behind
        );
        assert_eq!(standing(&rc, Some(&build("0.1.57", "d"))), Standing::Behind);
        assert_eq!(standing(&rc, Some(&rc)), Standing::Current);
        assert_eq!(
            standing(&rc, Some(&build("0.1.58-rc.2", "other"))),
            Standing::Behind
        );
    }

    #[test]
    fn only_a_program_on_the_apps_build_or_newer_replaces_a_hub() {
        let app = build("0.1.57", "aaaa1111");
        assert_eq!(replaceable(&app, Some(&app)), Ok(()));
        assert_eq!(replaceable(&app, Some(&build("0.1.58", "b"))), Ok(()));
        // A stale dev hub at the same version, or an older or silent one.
        for stale in [
            Some(build("0.1.57", "cbe0ada0")),
            Some(build("0.1.56", "a")),
            None,
        ] {
            let refused = replaceable(&app, stale.as_ref()).unwrap_err();
            assert!(refused.contains("rebuild or reinstall"), "{refused}");
        }
    }

    #[test]
    fn a_stale_installed_hub_is_refused_before_the_hub_is_stopped() {
        let root = tempfile::tempdir().unwrap();
        let bin = root.path().join("bin");
        fs::create_dir_all(&bin).unwrap();
        let program = bin.join(HUB);
        fs::write(&program, "#!/bin/sh\necho threadlane-hub 0.0.1 0123abcd\n").unwrap();
        let mut perms = fs::metadata(&program).unwrap().permissions();
        std::os::unix::fs::PermissionsExt::set_mode(&mut perms, 0o755);
        fs::set_permissions(&program, perms).unwrap();
        let mut hub = Command::new("sleep").arg("30").spawn().unwrap();
        let socket = root.path().join("spaces/Work/hub.sock");
        let refused = restart(root.path(), &socket, "Work", hub.id()).unwrap_err();
        assert!(refused.contains("0.0.1 (0123abcd)"), "{refused}");
        assert!(
            hub.try_wait().unwrap().is_none(),
            "the hub must keep running"
        );
        hub.kill().unwrap();
        hub.wait().unwrap();
    }

    #[test]
    fn reads_the_hub_version_line() {
        assert_eq!(
            parse_version("threadlane-hub 0.1.57 cbe0ada0f29c\n"),
            Some(build("0.1.57", "cbe0ada0f29c"))
        );
        assert_eq!(parse_version("error: unknown argument \"--version\""), None);
    }

    #[test]
    fn only_the_cli_inside_a_macos_bundle_is_a_source() {
        assert_eq!(
            bundled_cli(Path::new(
                "/Applications/Threadlane.app/Contents/MacOS/threadlane-desktop"
            )),
            Some(PathBuf::from(
                "/Applications/Threadlane.app/Contents/MacOS/threadlane"
            ))
        );
        // A Linux desktop in the default or a custom THREADLANE_BIN_DIR:
        // the CLI beside it is never used to update another folder's CLI.
        for linux in [
            "/home/a/.local/bin/threadlane-desktop",
            "/opt/threadlane/bin/threadlane-desktop",
            "/opt/Contents/MacOS/threadlane-desktop",
            "/Applications/Threadlane.app/Contents/MacOS/threadlane-hub",
        ] {
            assert_eq!(bundled_cli(Path::new(linux)), None, "{linux}");
        }
    }

    #[test]
    fn lists_the_clis_an_older_installer_left_for_app_settings() {
        use threadlane_testkit::script::write_executable;
        let cli = |path: &Path, version: &str| {
            write_executable(path, &format!("#!/bin/sh\necho 'threadlane {version}'\n"));
        };
        let dir = tempfile::tempdir().unwrap();
        let bundled = dir.path().join("bundled");
        cli(&bundled, "0.1.58");
        // An older installer's layout: CLI and hub, no record.
        let earlier = dir.path().join("earlier");
        fs::create_dir(&earlier).unwrap();
        cli(&earlier.join(cli::CLI), "0.1.57");
        cli(&earlier.join(HUB), "0.1.57");
        // Someone's own CLI, alone in its folder.
        let own = dir.path().join("own");
        fs::create_dir(&own).unwrap();
        cli(&own.join(cli::CLI), "0.1.57");
        let targets = [earlier.join(cli::CLI), own.join(cli::CLI)];
        let before = fs::read(&targets[0]).unwrap();
        let (notices, listed) = sync_clis(&bundled, &targets);
        assert_eq!(
            listed.iter().map(cli::Earlier::path).collect::<Vec<_>>(),
            vec![targets[0].as_path()]
        );
        assert_eq!(notices.len(), 1, "{notices:?}");
        assert_eq!(fs::read(&targets[0]).unwrap(), before);

        // Asked to, it is updated once it proves to be release 0.1.57's
        // CLI, and recorded, so the next start brings it along like any
        // other and lists it no more.
        let release = dir.path().join("release");
        fs::write(&release, &before).unwrap();
        let published = |version: &semver::Version| {
            if *version == semver::Version::new(0, 1, 57) {
                cli::published_digest(&release)
            } else {
                Ok(None)
            }
        };
        let repaired = cli::repair(
            &bundled,
            &listed[0],
            &semver::Version::new(0, 1, 58),
            &published,
        )
        .unwrap();
        let done = repair_notice(&targets[0], repaired).unwrap();
        assert!(done.contains("from 0.1.57 to 0.1.58"), "{done}");
        assert_eq!(fs::read(&targets[0]).unwrap(), fs::read(&bundled).unwrap());
        let (notices, listed) = sync_clis(&bundled, &targets);
        assert!(listed.is_empty() && notices.is_empty(), "{notices:?}");
    }

    #[test]
    fn a_cli_in_a_custom_folder_no_installer_listed_is_found_once_chosen() {
        use threadlane_testkit::script::write_executable;
        let cli = |path: &Path, version: &str| {
            write_executable(path, &format!("#!/bin/sh\necho 'threadlane {version}'\n"));
        };
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        fs::create_dir(&home).unwrap();
        let bundled = dir.path().join("bundled");
        cli(&bundled, "0.1.58");
        // install.sh from before the folder list, with THREADLANE_BIN_DIR:
        // CLI and hub in a custom folder, no record, nothing listed.
        let custom = dir.path().join("opt/bin");
        fs::create_dir_all(&custom).unwrap();
        let target = custom.join(cli::CLI);
        cli(&target, "0.1.57");
        cli(&custom.join(HUB), "0.1.57");
        let listed = || fs::read_to_string(home.join(cli::DIRS)).unwrap_or_default();
        assert!(!cli::targets(&home, &listed()).contains(&target));

        // Chosen in App Settings, it is offered for an update.
        let earlier = earlier_cli_in(&custom).unwrap();
        assert_eq!(earlier.path(), target);
        let release = dir.path().join("release");
        fs::copy(&target, &release).unwrap();
        let published = |version: &semver::Version| {
            if *version == semver::Version::new(0, 1, 57) {
                cli::published_digest(&release)
            } else {
                Ok(None)
            }
        };
        let repaired = cli::repair(
            &bundled,
            &earlier,
            &semver::Version::new(0, 1, 58),
            &published,
        )
        .unwrap();
        assert!(matches!(repaired, cli::Sync::Updated { .. }));
        keep_listed(&home, &target).unwrap();
        keep_listed(&home, &target).unwrap();
        assert_eq!(listed().lines().count(), 1);

        // Now listed and recorded, the next update brings it along.
        let targets = cli::targets(&home, &listed());
        let resolved = fs::canonicalize(&custom).unwrap().join(cli::CLI);
        assert!(targets.contains(&resolved), "{targets:?}");
        let newer = dir.path().join("newer");
        cli(&newer, "0.1.59");
        let (notices, _) = sync_clis(&newer, &targets);
        assert!(
            notices.iter().any(|notice| notice
                .as_ref()
                .is_ok_and(|text| text.contains("from 0.1.58 to 0.1.59"))),
            "{notices:?}"
        );

        // Other folders are explained, not offered.
        let empty = dir.path().join("empty");
        fs::create_dir(&empty).unwrap();
        assert!(
            earlier_cli_in(&empty)
                .unwrap_err()
                .contains("no threadlane CLI")
        );
        assert!(
            earlier_cli_in(&custom)
                .unwrap_err()
                .contains("newer installer")
        );
        let own = dir.path().join("own");
        fs::create_dir(&own).unwrap();
        cli(&own.join(cli::CLI), "0.1.57");
        assert!(
            earlier_cli_in(&own)
                .unwrap_err()
                .contains("no threadlane-hub")
        );
        let linked = dir.path().join("linked");
        fs::create_dir(&linked).unwrap();
        std::os::unix::fs::symlink(&target, linked.join(cli::CLI)).unwrap();
        cli(&linked.join(HUB), "0.1.57");
        assert!(
            earlier_cli_in(&linked)
                .unwrap_err()
                .contains("symbolic link")
        );
    }

    #[test]
    fn says_what_an_update_the_user_asked_for_did() {
        let target = Path::new("/home/a/.local/bin/threadlane");
        assert!(
            repair_notice(target, cli::Sync::Current)
                .is_ok_and(|text| text.contains("left as it is"))
        );
        for refused in [
            cli::Sync::Missing,
            cli::Sync::NotOurs("it is a symbolic link"),
            cli::Sync::UnknownVersion,
        ] {
            assert!(repair_notice(target, refused).is_err());
        }
    }

    #[test]
    fn says_only_when_the_cli_changed_or_could_not() {
        let target = Path::new("/home/a/.local/bin/threadlane");
        let updated = cli::Sync::Updated {
            from: semver::Version::new(0, 1, 57),
            to: semver::Version::new(0, 1, 58),
        };
        assert_eq!(
            cli_notice(target, Ok(updated)),
            Some(Ok(
                "Updated the threadlane CLI at /home/a/.local/bin/threadlane from 0.1.57 to 0.1.58."
                    .to_owned()
            ))
        );
        for quiet in [
            cli::Sync::Current,
            cli::Sync::UnknownVersion,
            cli::Sync::Missing,
            cli::Sync::NotOurs("it is a symbolic link"),
        ] {
            assert_eq!(cli_notice(target, Ok(quiet)), None);
        }
        assert_eq!(
            cli_notice(target, Err("Permission denied".to_owned())),
            Some(Err(
                "The threadlane CLI at /home/a/.local/bin/threadlane could not be synced to this app's build: Permission denied."
                    .to_owned()
            ))
        );
        // One an older installer wrote: how to let the app keep it updated.
        let earlier = cli_notice(target, Ok(cli::Sync::EarlierInstall));
        assert!(
            matches!(&earlier, Some(Ok(text)) if text.contains("Update CLI in App Settings")),
            "{earlier:?}"
        );
    }
}
