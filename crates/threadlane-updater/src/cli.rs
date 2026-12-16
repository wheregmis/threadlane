//! Keeps the `threadlane` CLI that came with a release package on the
//! app's build.
//!
//! A release package carries the CLI beside the app. `install.sh` puts it in
//! its bin folder (`~/.local/bin` unless `THREADLANE_BIN_DIR` says
//! otherwise) and writes [RECORD] there: one line per file it wrote, the
//! SHA-256 of the release's CLI, that release's version and which file it
//! wrote (device and inode). [sync] replaces the CLI only while it is still
//! that very file with those bytes, so a CLI you built, linked or installed
//! another way, even a byte-identical copy of a release, is never touched.
//! It never downgrades: a CLI whose version the record does not give is
//! left as it is. It swaps the file with a rename, so a
//! `threadlane` still running keeps its old file and is never stopped.
//! The installed CLI is never run: whether it is ours and which version it
//! is come only from the record and the file's bytes and identity. A CLI
//! an installer from before the record wrote has no record, so it is left
//! as it is ([Sync::EarlierInstall]) until the user asks the app to update
//! it ([repair]), which adopts it only when its bytes are the CLI a signed
//! Threadlane release published.
//! App processes syncing the same folder take turns on an OS lock on its
//! [LOCK] file, held from the first read of the record to the last write.

use std::fs::{self, File, OpenOptions, Permissions};
use std::io::{ErrorKind, Read as _};
use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, ensure};
use semver::Version;
use sha2::{Digest as _, Sha256};

/// The CLI's file name.
pub const CLI: &str = "threadlane";

/// Beside the CLI: `<sha256> <version> <device>:<inode>` of each copy a
/// Threadlane installer wrote.
pub const RECORD: &str = ".threadlane.sha256";

/// How long a CLI gets to answer `--version`.
const VERSION_TIMEOUT: Duration = Duration::from_secs(5);

/// What [sync] found or did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sync {
    /// The CLI was on `from` and is now on `to`.
    Updated { from: Version, to: Version },
    /// Already on this build or a newer one.
    Current,
    /// Ours, but the record does not say which version it is, so it is
    /// left as it is rather than risk a downgrade.
    UnknownVersion,
    /// No CLI there.
    Missing,
    /// No record, but `threadlane-hub` beside it, the way an installer
    /// from before the record left it. Nothing yet shows a Threadlane
    /// installer wrote this CLI, so it is left as it is, never run, until
    /// the user asks for [repair].
    EarlierInstall,
    /// A CLI a Threadlane installer did not write, or one changed since:
    /// left as it is, for the reason given.
    NotOurs(&'static str),
}

/// Under `$HOME`, where `install.sh` on macOS lists each bin folder it put
/// a CLI in, one absolute path per line. The app, started from Finder or
/// the Dock, cannot see the `THREADLANE_BIN_DIR` an install used, so this
/// is how it finds a CLI installed outside `~/.local/bin`.
pub const DIRS: &str = "Library/Application Support/Threadlane/cli-dirs";

/// The CLIs a macOS app keeps on its build, for the user whose home is
/// `home`: `~/.local/bin/threadlane`, where `install.sh` puts it by
/// default, then one in each absolute folder `listed` (the [DIRS] file)
/// names, each once. Each is still synced only if an installer recorded it.
pub fn targets(home: &Path, listed: &str) -> Vec<PathBuf> {
    let mut targets = vec![home.join(".local/bin").join(CLI)];
    for line in listed.lines() {
        let dir = Path::new(line);
        let target = dir.join(CLI);
        if dir.is_absolute() && !targets.contains(&target) {
            targets.push(target);
        }
    }
    targets
}

/// [targets] for this user: `$HOME` and its [DIRS] file. An unreadable
/// list leaves the default.
pub fn installed_targets() -> Vec<PathBuf> {
    let Some(home) = std::env::var_os("HOME").filter(|home| !home.is_empty()) else {
        return Vec::new();
    };
    let home = Path::new(&home);
    targets(
        home,
        &fs::read_to_string(home.join(DIRS)).unwrap_or_default(),
    )
}

/// Lists `dir`, the folder of a CLI the user chose to have the app keep
/// on its build, in the [DIRS] file under `home`, as `install.sh` on macOS
/// lists the folders it installs into, so later app updates find it. Each
/// folder is listed once, by its resolved path. Installers and app
/// processes extending the list take turns on the OS lock on its `.lock`
/// file, as `install.sh` does, and it is replaced in one rename.
pub fn register(home: &Path, dir: &Path) -> Result<()> {
    let dir = fs::canonicalize(dir).context("Cannot resolve the threadlane CLI's folder")?;
    let line = dir.to_str().filter(|line| !line.contains('\n')).context(
        "Cannot list the threadlane CLI's folder: its path cannot be written as one line",
    )?;
    let list = home.join(DIRS);
    let parent = list.parent().context("The folder list has no folder")?;
    fs::create_dir_all(parent).context("Cannot list the threadlane CLI's folder")?;
    let lock = OpenOptions::new()
        .create(true)
        .append(true)
        .open(list.with_file_name("cli-dirs.lock"))
        .context("Cannot open the folder list's lock")?;
    lock.lock().context("Cannot lock the folder list")?;
    let listed = match fs::read_to_string(&list) {
        Ok(listed) => listed,
        Err(error) if error.kind() == ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error).context("Cannot read the folder list"),
    };
    if listed.lines().any(|listed| listed == line) {
        return Ok(());
    }
    let mut text = listed;
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(line);
    text.push('\n');
    let staged = Staged(staging_path(parent, "cli-dirs"));
    fs::write(&staged.0, text)?;
    fs::set_permissions(&staged.0, Permissions::from_mode(0o644))?;
    File::open(&staged.0)?.sync_all()?;
    fs::rename(&staged.0, &list).context("Cannot list the threadlane CLI's folder")?;
    sync_dir(parent)
}

/// Brings the CLI at `target` to the build of `source`, when a Threadlane
/// installer recorded `target` and it is older. A CLI no installer
/// recorded is left alone, and the installed CLI is never run.
pub fn sync(source: &Path, target: &Path) -> Result<Sync> {
    sync_inner(source, target, None)
}

pub(super) struct DesktopUpdate<'a> {
    pub(super) staged: &'a Path,
    pub(super) target: &'a Path,
    pub(super) commit: &'a dyn Fn() -> Result<()>,
}

/// Update both installed release files under the same lock. If the CLI is
/// not managed (or does not need replacing), update just the desktop.
pub(super) fn sync_pair(source: &Path, target: &Path, desktop: DesktopUpdate<'_>) -> Result<()> {
    recover_pair(desktop.target)?;
    sync_inner(source, target, Some(&desktop)).map(|_| ())
}

fn sync_inner(source: &Path, target: &Path, desktop: Option<&DesktopUpdate<'_>>) -> Result<Sync> {
    let finish = |result| {
        if let Some(desktop) = desktop
            && !matches!(result, Sync::Updated { .. })
        {
            (desktop.commit)()?;
        }
        Ok(result)
    };
    // Checked before the lock, so no lock file is ever made in a folder no
    // Threadlane installer recorded a CLI in.
    if let Some(skip) = not_ours(target)? {
        return finish(skip);
    }
    let record = record_path(target)?;
    match fs::symlink_metadata(&record) {
        Ok(_) => {}
        Err(error) if error.kind() == ErrorKind::NotFound => return finish(unrecorded(target)),
        Err(error) => return Err(error).context("Cannot read the threadlane CLI's record"),
    }
    let dir = target.parent().context("The CLI has no folder")?;
    // Held from the first read of the record through the last write, by
    // every app process syncing this folder, so no sync acts on a record
    // another one is changing.
    let _lock = lock(dir)?;
    let desktop_path = dir.join("threadlane-desktop");
    recover_locked(&desktop_path, dir)?;
    finish(locked_sync(source, target, dir, &record, desktop)?)
}

/// Whether [sync] would consider replacing the CLI at `target` with a
/// build of version `to`: a Threadlane installer recorded this very file,
/// and its recorded version is older than `to` or not given. Reads only
/// the record and the file, without the lock, so it is a hint for whether
/// a source is worth fetching; [sync] decides afresh.
pub fn may_update(target: &Path, to: &Version) -> Result<bool> {
    if not_ours(target)?.is_some() {
        return Ok(false);
    }
    let recorded = match fs::read_to_string(record_path(target)?) {
        Ok(recorded) => recorded,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error).context("Cannot read the threadlane CLI's record"),
    };
    let Some(installed) = print(target)? else {
        return Ok(false);
    };
    Ok(recorded
        .lines()
        .find_map(|line| entry(line, &installed))
        .is_some_and(|version| Version::parse(version).map_or(true, |from| from < *to)))
}

const UNRECORDED: &str = "no Threadlane installer recorded it";

/// A CLI an installer from before the record left ([Sync::EarlierInstall]):
/// its path and which file, with which bytes, it was when it was found.
/// [repair] acts only on that very file, so a confirmation shown for it
/// never applies to a file put there since.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Earlier {
    path: PathBuf,
    print: Print,
}

impl Earlier {
    /// Where the CLI is.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

/// The CLI at `target`, when it is a regular file with no [RECORD] beside
/// it and `threadlane-hub` beside it, the way an installer from before the
/// record left it. Reads only the file, never runs it.
pub fn earlier_install(target: &Path) -> Result<Option<Earlier>> {
    if !unrecorded_layout(target) {
        return Ok(None);
    }
    Ok(print(target)?.map(|print| Earlier {
        path: target.to_path_buf(),
        print,
    }))
}

/// Whether `target` is a regular file with no [RECORD] beside it and
/// `threadlane-hub` beside it.
fn unrecorded_layout(target: &Path) -> bool {
    let regular = fs::symlink_metadata(target).is_ok_and(|metadata| metadata.file_type().is_file());
    let unrecorded = record_path(target).is_ok_and(|record| {
        fs::symlink_metadata(record).is_err_and(|error| error.kind() == ErrorKind::NotFound)
    });
    regular && unrecorded && hub_beside(target)
}

/// What an unrecorded CLI at `target` is.
fn unrecorded(target: &Path) -> Sync {
    if hub_beside(target) {
        Sync::EarlierInstall
    } else {
        Sync::NotOurs(UNRECORDED)
    }
}

/// Whether the folder of `target`, which has no [RECORD], looks the way an
/// installer from before the record left it: `threadlane-hub` beside the CLI.
fn hub_beside(target: &Path) -> bool {
    fs::symlink_metadata(target.with_file_name("threadlane-hub"))
        .is_ok_and(|metadata| metadata.file_type().is_file())
}

/// [sync], with the install folder's [LOCK] held.
fn locked_sync(
    source: &Path,
    target: &Path,
    dir: &Path,
    record: &Path,
    desktop: Option<&DesktopUpdate<'_>>,
) -> Result<Sync> {
    // Read afresh: another process may have changed it while this one
    // waited for the lock.
    if let Some(skip) = not_ours(target)? {
        return Ok(skip);
    }
    let recorded = match fs::read_to_string(record) {
        Ok(recorded) => recorded,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(unrecorded(target)),
        Err(error) => return Err(error).context("Cannot read the threadlane CLI's record"),
    };
    recorded_sync(source, target, dir, record, &recorded, desktop)
}

/// [locked_sync] for a CLI whose folder's record reads `recorded`.
fn recorded_sync(
    source: &Path,
    target: &Path,
    dir: &Path,
    record: &Path,
    recorded: &str,
    desktop: Option<&DesktopUpdate<'_>>,
) -> Result<Sync> {
    let Some(installed) = print(target)? else {
        return Ok(Sync::NotOurs("it changed while it was being read"));
    };
    // Both the bytes and the file must be the ones recorded: a copy of the
    // same release that another tool put there is a different file.
    let Some(entry) = recorded.lines().find_map(|line| entry(line, &installed)) else {
        return Ok(Sync::NotOurs(
            "it changed since a Threadlane installer wrote it",
        ));
    };
    // The record's version is tied to these exact bytes. The installed CLI
    // is never run to ask it, so a record without one leaves it as it is.
    let Ok(from) = Version::parse(entry) else {
        return Ok(Sync::UnknownVersion);
    };
    replace(source, target, dir, record, &installed, from, desktop)
}

/// Replaces the CLI at `target`, the file `installed` on version `from`,
/// with the build of `source`, unless that build is not newer.
fn replace(
    source: &Path,
    target: &Path,
    dir: &Path,
    record: &Path,
    installed: &Print,
    from: Version,
    desktop: Option<&DesktopUpdate<'_>>,
) -> Result<Sync> {
    // A first look at the bundled CLI, so an app already on the installed
    // build copies nothing. It decides only to leave the CLI alone: what is
    // installed is decided by the staged copy below. A source that cannot
    // run where it is (a package unpacked in a temporary folder mounted
    // without execution) is asked only once staged beside the CLI.
    if let Some(bundled) = version(source)
        && from >= bundled
    {
        ensure!(
            desktop.is_none() || from == bundled,
            "A newer managed CLI is already installed"
        );
        return Ok(Sync::Current);
    }

    // Staged first, then asked its version, so the version recorded is
    // that of the bytes renamed into place, even if the bundle changes
    // while this runs.
    let staged = Staged(staging_path(dir, CLI));
    fs::copy(source, &staged.0).context("Cannot stage the threadlane CLI")?;
    fs::set_permissions(&staged.0, Permissions::from_mode(0o755))?;
    File::open(&staged.0)?.sync_all()?;
    let written = print(&staged.0)?.context("The staged threadlane CLI changed")?;
    let to = version(&staged.0).context("The bundled threadlane CLI reports no version")?;
    ensure!(
        print(&staged.0)?.as_ref() == Some(&written),
        "The staged threadlane CLI changed"
    );
    if from >= to {
        ensure!(
            desktop.is_none() || from == to,
            "A newer managed CLI is already installed"
        );
        return Ok(Sync::Current);
    }
    let mode = fs::symlink_metadata(target)?.permissions().mode() & 0o777;
    fs::set_permissions(&staged.0, Permissions::from_mode(mode))?;
    File::open(&staged.0)?.sync_all()?;
    if !still_ours(target, installed)? {
        return Ok(Sync::NotOurs("it changed while it was being updated"));
    }
    // The record names both files before the swap, so whichever one is in
    // place if the app stops here, the next start still knows it as ours.
    // A rename keeps the staged file's identity, so its entry names the
    // file that will be in place.
    write_record(dir, record, &[(installed, &from), (&written, &to)])?;
    // Checked once more right before the rename: only something other than
    // a Threadlane app (which would wait for the lock) can have changed it.
    // The record is left as written, since it names only the old file and
    // the staged one, neither of which is in place, so it marks nothing
    // else as ours. A CLI replaced in the moment between this check and the
    // rename can still be overwritten; no rename can compare and swap a
    // file.
    if !still_ours(target, installed)? {
        return Ok(Sync::NotOurs("it changed while it was being updated"));
    }
    if let Some(desktop) = desktop {
        stage_pair(dir, target, &staged.0, desktop.staged)?;
        if !still_ours(target, installed)? {
            recover_locked(desktop.target, dir)?;
            return Ok(Sync::NotOurs("it changed while it was being updated"));
        }
    }
    let swap = || {
        // A running CLI keeps its old file after the rename.
        fs::rename(&staged.0, target).context("Cannot replace the threadlane CLI")?;
        sync_dir(dir)?;
        if let Some(desktop) = desktop {
            (desktop.commit)()?;
        }
        Ok(())
    };
    let result: Result<()> = swap();
    if let Some(desktop) = desktop
        && let Err(recovery) = recover_locked(desktop.target, dir)
    {
        return match result {
            Ok(()) => Err(recovery),
            Err(error) => {
                Err(error.context(format!("Cannot recover the update pair: {recovery:#}")))
            }
        };
    }
    result?;
    write_record(dir, record, &[(&written, &to)])?;
    Ok(Sync::Updated { from, to })
}

// Hard links keep the exact old CLI and record identities through interruption.
// The new desktop's identity is the commit marker; no separate flag can get
// ahead of the final rename. The journal itself appears/disappears atomically.
const PAIR: &str = ".threadlane-update-pair";
const OLD_CLI: &str = "old-cli";
const NEW_CLI: &str = "new-cli";
const NEW_DESKTOP: &str = "new-desktop";

fn stage_pair(dir: &Path, old_cli: &Path, new_cli: &Path, desktop: &Path) -> Result<()> {
    let staged = tempfile::tempdir_in(dir)?;
    fs::hard_link(old_cli, staged.path().join(OLD_CLI))?;
    fs::hard_link(new_cli, staged.path().join(NEW_CLI))?;
    fs::hard_link(desktop, staged.path().join(NEW_DESKTOP))?;
    sync_dir(staged.path())?;
    fs::rename(staged.path(), dir.join(PAIR))
        .context("Cannot journal the desktop and CLI update")?;
    sync_dir(dir)
}

/// Recover a managed Linux pair before startup CLI reconciliation. Ordinary
/// installations do not get a lock file merely because the app starts.
pub(super) fn recover_pair(desktop: &Path) -> Result<()> {
    let dir = desktop.parent().context("The desktop has no folder")?;
    match fs::symlink_metadata(dir.join(PAIR)) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.into()),
        Ok(_) => {}
    }
    let _lock = lock(dir)?;
    recover_locked(desktop, dir)
}

fn recover_locked(desktop: &Path, dir: &Path) -> Result<()> {
    let pair = dir.join(PAIR);
    match fs::symlink_metadata(&pair) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.into()),
        Ok(metadata) => ensure!(metadata.is_dir(), "Invalid Threadlane update journal"),
    }
    // If the desktop rename landed, keep the new CLI. Otherwise restore
    // the original only if the CLI in place is exactly the one we swapped in.
    let new_desktop = fs::symlink_metadata(pair.join(NEW_DESKTOP))?;
    let committed = fs::symlink_metadata(desktop)
        .is_ok_and(|metadata| metadata.is_file() && Id::of(&metadata) == Id::of(&new_desktop));
    if !committed {
        let new = print(&pair.join(NEW_CLI))?.context("Missing staged CLI in update journal")?;
        let target = dir.join(CLI);
        if still_ours(&target, &new)? {
            let old =
                print(&pair.join(OLD_CLI))?.context("Missing previous CLI in update journal")?;
            let recorded = fs::read_to_string(dir.join(RECORD))?;
            ensure!(
                recorded.lines().any(|line| entry(line, &old).is_some())
                    && recorded.lines().any(|line| entry(line, &new).is_some()),
                "The managed CLI record changed during the interrupted update"
            );
            // Keep the journal intact until the rollback rename is durable.
            let restored = tempfile::tempdir_in(dir)?;
            let previous = restored.path().join(CLI);
            fs::hard_link(pair.join(OLD_CLI), &previous)?;
            if still_ours(&target, &new)? {
                fs::rename(previous, target)
                    .context("Cannot restore the previous Threadlane CLI")?;
            }
        }
    }
    sync_dir(dir)?;
    let cleared = tempfile::tempdir_in(dir)?;
    fs::rename(pair, cleared.path().join(PAIR))?;
    sync_dir(dir)
}

/// The most releases [repair] checks a CLI against.
const MOST_RELEASES_CHECKED: usize = 16;

/// The SHA-256 of the CLI that release `version` published for this
/// platform, as its signed manifest proves it, or `None` when there is no
/// such release or it published no CLI for this platform.
pub type Published<'a> = &'a dyn Fn(&Version) -> Result<Option<String>>;

/// Brings the CLI an installer from before the record left (`earlier`,
/// from [earlier_install]) to the build of `source`, version `bundled`,
/// once the user asked for exactly that. It is never run: it is adopted
/// only while it is the very file the user was asked about and its bytes
/// are, byte for byte, the CLI a Threadlane release published
/// (`published`), which gives its version. The releases checked are those
/// whose version appears in its bytes, no newer than `bundled`, newest
/// first. It is then recorded as a Threadlane installer would and replaced
/// only when `source` is newer, so never with an older build. Any other
/// file there is left alone. A CLI recorded since is synced as [sync] does.
pub fn repair(
    source: &Path,
    earlier: &Earlier,
    bundled: &Version,
    published: Published,
) -> Result<Sync> {
    let target = earlier.path.as_path();
    if recorded(target) {
        return sync(source, target);
    }
    if !unrecorded_layout(target) || !still_ours(target, &earlier.print)? {
        return Ok(Sync::NotOurs(CHANGED_SINCE_ASKED));
    }
    let Some(from) = published_version(target, &earlier.print.hash, bundled, published)? else {
        return Ok(Sync::NotOurs(
            "it is not the CLI a Threadlane release published",
        ));
    };
    let record = record_path(target)?;
    let dir = target.parent().context("The CLI has no folder")?;
    let _lock = lock(dir)?;
    // Read afresh under the lock: an installer may have recorded it, or
    // something else replaced it, while the releases were checked.
    if recorded(target) {
        return locked_sync(source, target, dir, &record, None);
    }
    if !unrecorded_layout(target) || !still_ours(target, &earlier.print)? {
        return Ok(Sync::NotOurs(CHANGED_SINCE_ASKED));
    }
    // Adopted: from here on it is as recorded as one install.sh wrote.
    write_record(dir, &record, &[(&earlier.print, &from)])?;
    replace(source, target, dir, &record, &earlier.print, from, None)
}

/// Why [repair] left a CLI that is no longer the file the user asked about.
pub const CHANGED_SINCE_ASKED: &str = "it changed since you chose to update it";

/// Whether a [RECORD] is beside `target`.
fn recorded(target: &Path) -> bool {
    record_path(target).is_ok_and(|record| fs::symlink_metadata(record).is_ok())
}

/// The version of the release that published, byte for byte, the CLI at
/// `target` whose SHA-256 is `hash`, among the releases no newer than
/// `bundled` whose version appears in its bytes. An error only when no
/// release matched and one could not be checked.
fn published_version(
    target: &Path,
    hash: &str,
    bundled: &Version,
    published: Published,
) -> Result<Option<Version>> {
    let mut candidates: Vec<Version> = versions_in(&fs::read(target)?)
        .into_iter()
        .filter(|version| version <= bundled)
        .collect();
    candidates.sort_unstable_by(|a, b| b.cmp(a));
    candidates.dedup();
    let mut unchecked = None;
    for version in candidates.into_iter().take(MOST_RELEASES_CHECKED) {
        match published(&version) {
            Ok(Some(digest)) if digest == hash => return Ok(Some(version)),
            Ok(_) => {}
            Err(error) => {
                unchecked.get_or_insert(error.context(format!("Cannot check release {version}")));
            }
        }
    }
    unchecked.map_or(Ok(None), Err)
}

/// Each stable `<major>.<minor>.<patch>` written out in `bytes`, not part
/// of a longer run of digits and dots: the versions a release's CLI may be.
fn versions_in(bytes: &[u8]) -> Vec<Version> {
    let part = |byte: &u8| byte.is_ascii_digit() || *byte == b'.';
    let mut versions = Vec::new();
    let mut start = 0;
    while start < bytes.len() {
        if !part(&bytes[start]) {
            start += 1;
            continue;
        }
        let end = bytes[start..]
            .iter()
            .position(|byte| !part(byte))
            .map_or(bytes.len(), |length| start + length);
        if let Ok(text) = std::str::from_utf8(&bytes[start..end])
            && let Ok(version) = Version::parse(text)
            && !versions.contains(&version)
        {
            versions.push(version);
        }
        start = end;
    }
    versions
}

/// Which file a path names: its device and inode. A rename keeps it; a
/// copy, even a byte-identical one, gets a new one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Id {
    dev: u64,
    ino: u64,
}

impl std::fmt::Display for Id {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}", self.dev, self.ino)
    }
}

impl Id {
    fn of(metadata: &fs::Metadata) -> Self {
        Self {
            dev: metadata.dev(),
            ino: metadata.ino(),
        }
    }

    fn parse(text: &str) -> Option<Self> {
        let (dev, ino) = text.split_once(':')?;
        Some(Self {
            dev: dev.parse().ok()?,
            ino: ino.parse().ok()?,
        })
    }
}

/// A regular file's content hash and identity.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Print {
    hash: String,
    id: Id,
}

/// The [Print] of the regular file at `path`, or `None` when there is none
/// there (missing, a link or not a regular file) or it was replaced while
/// being read. The hash is read from the very file whose identity it gives.
fn print(path: &Path) -> Result<Option<Print>> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_file() => metadata,
        Ok(_) => return Ok(None),
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error).context("Cannot read the threadlane CLI"),
    };
    let mut file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error).context("Cannot read the threadlane CLI"),
    };
    let id = Id::of(&metadata);
    if Id::of(&file.metadata()?) != id {
        return Ok(None);
    }
    Ok(Some(Print {
        hash: digest_file(&mut file)?,
        id,
    }))
}

/// Why `target` is not a CLI [sync] may consider, if it is not one.
fn not_ours(target: &Path) -> Result<Option<Sync>> {
    let metadata = match fs::symlink_metadata(target) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Some(Sync::Missing)),
        Err(error) => return Err(error).context("Cannot read the installed threadlane CLI"),
    };
    Ok(if metadata.file_type().is_symlink() {
        Some(Sync::NotOurs("it is a symbolic link"))
    } else if !metadata.is_file() {
        Some(Sync::NotOurs("it is not a regular file"))
    } else {
        None
    })
}

/// Beside the CLI: the file every app process locks while it syncs that
/// folder's CLI. It is never removed, so every process locks the same file.
pub const LOCK: &str = ".threadlane.lock";

/// Takes the OS lock on `dir`'s [LOCK], waiting for any other process (or
/// thread) holding it. Released when the returned file is dropped, or when
/// its process exits.
fn lock(dir: &Path) -> Result<File> {
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join(LOCK))
        .context("Cannot open the threadlane CLI's lock")?;
    file.lock()
        .context("Cannot lock the threadlane CLI's folder")?;
    Ok(file)
}

/// A staging file, removed unless it was renamed into place.
struct Staged(PathBuf);

impl Drop for Staged {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// A staging name no other sync, in this process or another, is using.
fn staging_path(dir: &Path, name: &str) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    dir.join(format!(".{name}.{}.{n}.new", std::process::id()))
}

/// Whether `target` is still the very file, with the same bytes, as
/// `installed`.
fn still_ours(target: &Path, installed: &Print) -> Result<bool> {
    Ok(print(target)?.as_ref() == Some(installed))
}

/// Makes the renames in `dir` durable.
fn sync_dir(dir: &Path) -> Result<()> {
    File::open(dir)?
        .sync_all()
        .context("Cannot sync the threadlane CLI's folder")
}

/// Replaces the record in one rename, so it is never half written.
fn write_record(dir: &Path, record: &Path, entries: &[(&Print, &Version)]) -> Result<()> {
    let staged = Staged(staging_path(dir, RECORD.trim_start_matches('.')));
    let text: String = entries
        .iter()
        .map(|(print, version)| format!("{} {version} {}\n", print.hash, print.id))
        .collect();
    fs::write(&staged.0, text)?;
    File::open(&staged.0)?.sync_all()?;
    fs::rename(&staged.0, record).context("Cannot record the threadlane CLI")?;
    sync_dir(dir)
}

/// For a record line `<sha256> <version> <dev>:<inode>` naming
/// `installed`'s bytes and file: the version it gives (empty when it gives
/// none, as `<sha256> - <dev>:<inode>`).
fn entry<'a>(line: &'a str, installed: &Print) -> Option<&'a str> {
    let mut words = line.split_whitespace();
    (words.next()? == installed.hash).then_some(())?;
    let version = words.next()?;
    (Id::parse(words.next()?)? == installed.id).then_some(())?;
    Some(if version == "-" { "" } else { version })
}

fn record_path(target: &Path) -> Result<PathBuf> {
    Ok(target
        .parent()
        .context("The CLI has no folder")?
        .join(RECORD))
}

/// The SHA-256 of the file at `path`.
#[cfg(test)]
fn digest(path: &Path) -> Result<String> {
    digest_file(&mut File::open(path)?)
}

fn digest_file(file: &mut File) -> Result<String> {
    let mut hash = Sha256::new();
    let mut buffer = [0; 32 * 1024];
    loop {
        let size = file.read(&mut buffer)?;
        if size == 0 {
            break;
        }
        hash.update(&buffer[..size]);
    }
    Ok(hex::encode(hash.finalize()))
}

/// The version `program --version` reports as `threadlane <version>`.
fn version(program: &Path) -> Option<Version> {
    version_within(program, VERSION_TIMEOUT)
}

/// [version], giving up on a CLI that has not answered within `timeout`.
/// Only the `--version` process started here is stopped.
fn version_within(program: &Path, timeout: Duration) -> Option<Version> {
    let mut child = Command::new(program)
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    };
    status.success().then_some(())?;
    let mut stdout = String::new();
    child.stdout.take()?.read_to_string(&mut stdout).ok()?;
    parse_version(&stdout)
}

fn parse_version(text: &str) -> Option<Version> {
    let mut words = text.split_whitespace();
    (words.next()? == CLI).then_some(())?;
    Version::parse(words.next()?).ok()
}

/// The [RECORD] line `install.sh` would write for the CLI at `target`.
#[cfg(test)]
pub(crate) fn record_line(target: &Path, version: &str) -> String {
    let print = print(target).unwrap().unwrap();
    format!("{} {version} {}\n", print.hash, print.id)
}

/// The SHA-256 of a published package's CLI at `path`, or `None` when the
/// package has none there.
pub fn published_digest(path: &Path) -> Result<Option<String>> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_file() => {
            digest_file(&mut File::open(path)?).map(Some)
        }
        Ok(_) => Ok(None),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

/// Checks that `source` is a non-empty regular file, for a package's CLI.
pub(crate) fn packaged(source: &Path) -> Result<()> {
    let metadata = fs::symlink_metadata(source)?;
    ensure!(
        metadata.is_file() && metadata.len() > 0,
        "The release package has no threadlane CLI"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use threadlane_testkit::script::write_executable;

    fn cli(path: &Path, version: &str) {
        write_executable(
            path,
            &format!("#!/bin/sh\n[ \"$1\" = --version ] && echo 'threadlane {version}'\n"),
        );
    }

    /// A bin folder whose CLI an installer wrote, and a bundled CLI.
    fn setup(installed: &str, bundled: &str) -> (tempfile::TempDir, PathBuf, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("bin");
        fs::create_dir(&bin).unwrap();
        let target = bin.join(CLI);
        cli(&target, installed);
        fs::write(bin.join(RECORD), record_line(&target, installed)).unwrap();
        let source = dir.path().join("bundled");
        cli(&source, bundled);
        (dir, source, target)
    }

    #[test]
    fn updates_an_older_cli_an_installer_wrote() {
        let (_dir, source, target) = setup("0.1.57", "0.1.58");
        let synced = sync(&source, &target).unwrap();
        assert_eq!(
            synced,
            Sync::Updated {
                from: Version::new(0, 1, 57),
                to: Version::new(0, 1, 58)
            }
        );
        assert_eq!(fs::read(&target).unwrap(), fs::read(&source).unwrap());
        assert_eq!(
            fs::metadata(&target).unwrap().permissions().mode() & 0o777,
            0o755
        );
        // The record follows the new file, so the next update applies too.
        let record = fs::read_to_string(target.with_file_name(RECORD)).unwrap();
        assert_eq!(record, record_line(&target, "0.1.58"));
        // Nothing staged is left behind.
        let left: Vec<_> = fs::read_dir(target.parent().unwrap())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .filter(|name| name.to_string_lossy().ends_with(".new"))
            .collect();
        assert!(left.is_empty(), "{left:?}");
    }

    #[test]
    fn never_downgrades() {
        for installed in ["0.1.58", "0.1.59", "0.2.0"] {
            let (_dir, source, target) = setup(installed, "0.1.58");
            let before = fs::read(&target).unwrap();
            assert_eq!(
                sync(&source, &target).unwrap(),
                Sync::Current,
                "{installed}"
            );
            assert_eq!(fs::read(&target).unwrap(), before);
        }
    }

    /// Makes `target` fail to report its version, as a CLI that lost its
    /// execute bit would.
    fn unreadable(target: &Path) {
        fs::set_permissions(target, Permissions::from_mode(0o644)).unwrap();
        assert_eq!(version(target), None);
    }

    #[test]
    fn never_downgrades_a_newer_cli_whose_version_probe_fails() {
        // The record says 0.1.59: trusted, as it names these exact bytes.
        let (_dir, source, target) = setup("0.1.59", "0.1.58");
        unreadable(&target);
        let before = fs::read(&target).unwrap();
        assert_eq!(sync(&source, &target).unwrap(), Sync::Current);
        assert_eq!(fs::read(&target).unwrap(), before);

        // A record without a version, and a CLI that cannot say: left alone.
        let (_dir, source, target) = setup("0.1.59", "0.1.58");
        fs::write(target.with_file_name(RECORD), record_line(&target, "-")).unwrap();
        unreadable(&target);
        assert_eq!(sync(&source, &target).unwrap(), Sync::UnknownVersion);
        assert_eq!(fs::read(&target).unwrap(), before);

        // Nor is a CLI replaced whose `--version` fails, with no version recorded.
        let (_dir, source, target) = setup("0.1.59", "0.1.58");
        write_executable(&target, "#!/bin/sh\nexit 2\n");
        fs::write(target.with_file_name(RECORD), record_line(&target, "-")).unwrap();
        let before = fs::read(&target).unwrap();
        assert_eq!(sync(&source, &target).unwrap(), Sync::UnknownVersion);
        assert_eq!(fs::read(&target).unwrap(), before);
    }

    #[test]
    fn updates_an_older_recorded_cli_whose_version_probe_fails() {
        let (_dir, source, target) = setup("0.1.57", "0.1.58");
        unreadable(&target);
        assert_eq!(
            sync(&source, &target).unwrap(),
            Sync::Updated {
                from: Version::new(0, 1, 57),
                to: Version::new(0, 1, 58)
            }
        );
        assert_eq!(fs::read(&target).unwrap(), fs::read(&source).unwrap());
    }

    /// A CLI that leaves `ran` behind whenever it is run, saying `version`.
    fn watched_cli(path: &Path, version: &str, ran: &Path) {
        write_executable(
            path,
            &format!(
                "#!/bin/sh\ntouch '{}'\necho 'threadlane {version}'\n",
                ran.display()
            ),
        );
    }

    #[test]
    fn never_runs_a_cli_recorded_without_a_version() {
        let (dir, source, target) = setup("0.1.57", "0.1.58");
        let ran = dir.path().join("ran");
        watched_cli(&target, "0.1.57", &ran);
        fs::write(target.with_file_name(RECORD), record_line(&target, "-")).unwrap();
        let before = fs::read(&target).unwrap();
        assert_eq!(sync(&source, &target).unwrap(), Sync::UnknownVersion);
        assert_eq!(fs::read(&target).unwrap(), before);
        assert!(!ran.exists(), "the installed CLI was run");
    }

    #[test]
    fn leaves_a_cli_no_installer_recorded() {
        let (_dir, source, target) = setup("0.1.57", "0.1.58");
        fs::remove_file(target.with_file_name(RECORD)).unwrap();
        let before = fs::read(&target).unwrap();
        assert!(matches!(sync(&source, &target).unwrap(), Sync::NotOurs(_)));
        assert_eq!(fs::read(&target).unwrap(), before);
    }

    #[test]
    fn leaves_a_cli_replaced_since_it_was_installed() {
        let (_dir, source, target) = setup("0.1.57", "0.1.58");
        // Say `cargo install --root ~/.local` wrote over it.
        cli(&target, "0.1.40");
        let before = fs::read(&target).unwrap();
        assert!(matches!(sync(&source, &target).unwrap(), Sync::NotOurs(_)));
        assert_eq!(fs::read(&target).unwrap(), before);
    }

    #[test]
    fn leaves_a_byte_identical_cli_another_tool_installed() {
        let (dir, source, target) = setup("0.1.57", "0.1.58");
        // Another tool installs the same release's CLI: the same bytes, in a
        // new file, as a copy and rename would leave it.
        let before = fs::read(&target).unwrap();
        let copy = dir.path().join("copy");
        fs::copy(&target, &copy).unwrap();
        fs::rename(&copy, &target).unwrap();
        assert_eq!(fs::read(&target).unwrap(), before);
        assert_eq!(
            sync(&source, &target).unwrap(),
            Sync::NotOurs("it changed since a Threadlane installer wrote it")
        );
        assert_eq!(fs::read(&target).unwrap(), before);
    }

    #[test]
    fn records_the_version_of_the_bytes_it_installs_when_the_bundle_changes() {
        // The bundled CLI says 0.1.58, and while it is asked, the bundle is
        // swapped for 0.1.60, as a macOS app update exchanges the bundle.
        let (dir, source, target) = setup("0.1.57", "0.1.58");
        let swap = dir.path().join("swap");
        cli(&swap, "0.1.60");
        write_executable(
            &source,
            &format!(
                "#!/bin/sh\n[ -f '{swap}' ] && mv '{swap}' '{source}'\n\
                 [ \"$1\" = --version ] && echo 'threadlane 0.1.58'\n",
                swap = swap.display(),
                source = source.display(),
            ),
        );
        let original = fs::read(&source).unwrap();
        assert_eq!(
            sync(&source, &target).unwrap(),
            Sync::Updated {
                from: Version::new(0, 1, 57),
                to: Version::new(0, 1, 60)
            }
        );
        // The bundle path was swapped by the first probe; the staged copy is
        // the 0.1.60 CLI, and it is what the record says was installed.
        assert_ne!(fs::read(&target).unwrap(), original);
        assert_eq!(fs::read(&target).unwrap(), fs::read(&source).unwrap());
        assert_eq!(
            fs::read_to_string(target.with_file_name(RECORD)).unwrap(),
            record_line(&target, "0.1.60")
        );
        // So an app on 0.1.59 leaves it alone.
        let older = dir.path().join("older");
        cli(&older, "0.1.59");
        assert_eq!(sync(&older, &target).unwrap(), Sync::Current);
        assert_eq!(fs::read(&target).unwrap(), fs::read(&source).unwrap());
    }

    #[test]
    fn leaves_a_symlinked_cli_and_what_it_points_to() {
        let (dir, source, target) = setup("0.1.57", "0.1.58");
        let own = dir.path().join("my-build");
        fs::rename(&target, &own).unwrap();
        std::os::unix::fs::symlink(&own, &target).unwrap();
        // Even a record matching the linked file does not make it ours.
        fs::write(target.with_file_name(RECORD), record_line(&own, "0.1.57")).unwrap();
        let before = fs::read(&own).unwrap();
        assert_eq!(
            sync(&source, &target).unwrap(),
            Sync::NotOurs("it is a symbolic link")
        );
        assert!(
            fs::symlink_metadata(&target)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(fs::read(&own).unwrap(), before);
    }

    #[test]
    fn installs_nothing_where_there_is_no_cli() {
        let (_dir, source, target) = setup("0.1.57", "0.1.58");
        fs::remove_file(&target).unwrap();
        assert_eq!(sync(&source, &target).unwrap(), Sync::Missing);
        assert!(!target.exists());
    }

    #[test]
    fn recovers_when_the_app_stopped_during_a_swap() {
        // The app wrote the two-hash record, then stopped before the rename.
        let (dir, source, target) = setup("0.1.57", "0.1.58");
        let record = target.with_file_name(RECORD);
        fs::write(
            &record,
            record_line(&target, "0.1.57") + &record_line(&source, "0.1.58"),
        )
        .unwrap();
        assert!(matches!(
            sync(&source, &target).unwrap(),
            Sync::Updated { .. }
        ));
        assert_eq!(
            fs::read_to_string(&record).unwrap(),
            record_line(&target, "0.1.58")
        );

        // The app stopped after the rename, before the record was narrowed:
        // the new CLI is still known as ours and reported current.
        let (_dir2, source, target) = setup("0.1.57", "0.1.58");
        let staged = target.with_file_name(".threadlane.staged.new");
        fs::copy(&source, &staged).unwrap();
        fs::write(
            target.with_file_name(RECORD),
            record_line(&target, "0.1.57") + &record_line(&staged, "0.1.58"),
        )
        .unwrap();
        fs::rename(&staged, &target).unwrap();
        assert_eq!(sync(&source, &target).unwrap(), Sync::Current);
        // And a later build still updates it.
        let newer = dir.path().join("newer");
        cli(&newer, "0.1.59");
        assert!(matches!(
            sync(&newer, &target).unwrap(),
            Sync::Updated { .. }
        ));
    }

    #[test]
    fn gives_up_on_a_cli_that_does_not_answer() {
        let dir = tempfile::tempdir().unwrap();
        let hung = dir.path().join(CLI);
        write_executable(&hung, "#!/bin/sh\nexec sleep 30\n");
        let started = Instant::now();
        assert_eq!(version_within(&hung, Duration::from_millis(200)), None);
        assert!(started.elapsed() < Duration::from_secs(5));
        let answers = dir.path().join("answers");
        cli(&answers, "0.1.58");
        assert_eq!(
            version_within(&answers, Duration::from_secs(5)),
            Some(Version::new(0, 1, 58))
        );
    }

    #[test]
    fn overlapping_syncs_each_publish_what_they_recorded() {
        let (dir, _source, target) = setup("0.1.57", "0.1.58");
        let sources: Vec<PathBuf> = (58..62)
            .map(|patch| {
                let source = dir.path().join(format!("bundled-{patch}"));
                cli(&source, &format!("0.1.{patch}"));
                source
            })
            .collect();
        thread::scope(|scope| {
            for source in &sources {
                let target = &target;
                scope.spawn(move || sync(source, target).unwrap());
            }
        });
        let installed = fs::read(&target).unwrap();
        assert!(sources.iter().any(|s| fs::read(s).unwrap() == installed));
        let record = fs::read_to_string(target.with_file_name(RECORD)).unwrap();
        assert_eq!(record.lines().count(), 1, "{record}");
        let version = record.split_whitespace().nth(1).unwrap();
        assert_eq!(record, record_line(&target, version));
    }

    #[test]
    fn a_cli_changed_mid_update_is_no_longer_ours() {
        let (dir, _source, target) = setup("0.1.57", "0.1.58");
        let installed = print(&target).unwrap().unwrap();
        assert!(still_ours(&target, &installed).unwrap());
        // The same bytes, but another file.
        let copy = dir.path().join("copy");
        fs::copy(&target, &copy).unwrap();
        fs::rename(&copy, &target).unwrap();
        assert_eq!(digest(&target).unwrap(), installed.hash);
        assert!(!still_ours(&target, &installed).unwrap());
        let installed = print(&target).unwrap().unwrap();
        cli(&target, "0.1.40");
        assert!(!still_ours(&target, &installed).unwrap());
        fs::remove_file(&target).unwrap();
        assert!(!still_ours(&target, &installed).unwrap());
        let own = dir.path().join("own");
        cli(&own, "0.1.57");
        std::os::unix::fs::symlink(&own, &target).unwrap();
        assert!(!still_ours(&target, &print(&own).unwrap().unwrap()).unwrap());
    }

    #[test]
    fn a_record_that_cannot_be_read_is_an_error() {
        let (_dir, source, target) = setup("0.1.57", "0.1.58");
        let record = target.with_file_name(RECORD);
        fs::remove_file(&record).unwrap();
        // There, but not readable as a file.
        fs::create_dir(&record).unwrap();
        let before = fs::read(&target).unwrap();
        assert!(sync(&source, &target).is_err());
        assert_eq!(fs::read(&target).unwrap(), before);
    }

    #[test]
    fn leaves_an_earlier_install_without_running_it() {
        // An older installer's layout, with no record: the CLI could be the
        // release's or anyone's, and a genuine hub beside it proves nothing.
        let (dir, source, target) = setup("0.1.57", "0.1.58");
        fs::remove_file(target.with_file_name(RECORD)).unwrap();
        cli(&target.with_file_name("threadlane-hub"), "0.1.57");
        let ran = dir.path().join("ran");
        watched_cli(&target, "0.1.57", &ran);
        let before = fs::read(&target).unwrap();
        assert_eq!(sync(&source, &target).unwrap(), Sync::EarlierInstall);
        assert!(!may_update(&target, &Version::new(0, 1, 58)).unwrap());
        assert_eq!(fs::read(&target).unwrap(), before);
        assert!(!ran.exists(), "the unrecorded CLI was run");
        assert!(!target.with_file_name(RECORD).exists());
        assert!(!target.with_file_name(LOCK).exists());
    }

    #[test]
    fn leaves_an_unrecorded_byte_identical_copy_of_a_release_cli() {
        // Byte for byte a published CLI (here, the one the app bundles at
        // an older version), put there by another tool with no record.
        let (dir, source, target) = setup("0.1.57", "0.1.58");
        fs::remove_file(target.with_file_name(RECORD)).unwrap();
        cli(&target.with_file_name("threadlane-hub"), "0.1.57");
        let release = dir.path().join("release");
        cli(&release, "0.1.57");
        fs::copy(&release, &target).unwrap();
        let before = fs::read(&target).unwrap();
        assert_eq!(sync(&source, &target).unwrap(), Sync::EarlierInstall);
        assert_eq!(fs::read(&target).unwrap(), before);
        // Without a hub beside it, it is simply not ours.
        fs::remove_file(target.with_file_name("threadlane-hub")).unwrap();
        assert_eq!(sync(&source, &target).unwrap(), Sync::NotOurs(UNRECORDED));
        assert_eq!(fs::read(&target).unwrap(), before);
    }

    #[test]
    fn leaves_a_linked_earlier_install() {
        let (dir, source, target) = setup("0.1.57", "0.1.58");
        fs::remove_file(target.with_file_name(RECORD)).unwrap();
        cli(&target.with_file_name("threadlane-hub"), "0.1.57");
        let real = dir.path().join("real");
        fs::rename(&target, &real).unwrap();
        std::os::unix::fs::symlink(&real, &target).unwrap();
        assert_eq!(
            sync(&source, &target).unwrap(),
            Sync::NotOurs("it is a symbolic link")
        );
    }

    /// The default layout an installer from before the record left: the
    /// release's CLI on `installed` and the hub beside it, no record.
    fn setup_earlier(installed: &str, bundled: &str) -> (tempfile::TempDir, PathBuf, PathBuf) {
        let (dir, source, target) = setup(installed, bundled);
        fs::remove_file(target.with_file_name(RECORD)).unwrap();
        cli(&target.with_file_name("threadlane-hub"), installed);
        (dir, source, target)
    }

    /// Releases that each published the CLI whose bytes are those of the
    /// file given, as a signed manifest would prove; counts the lookups.
    struct Releases {
        published: Vec<(Version, String)>,
        offline: bool,
        lookups: std::cell::Cell<u32>,
    }

    impl Releases {
        fn of(published: &[(&str, &Path)]) -> Self {
            Self {
                published: published
                    .iter()
                    .map(|(version, cli)| (Version::parse(version).unwrap(), digest(cli).unwrap()))
                    .collect(),
                offline: false,
                lookups: std::cell::Cell::new(0),
            }
        }

        fn lookup(&self, version: &Version) -> Result<Option<String>> {
            self.lookups.set(self.lookups.get() + 1);
            ensure!(!self.offline, "Cannot reach Threadlane releases");
            Ok(self
                .published
                .iter()
                .find(|(published, _)| published == version)
                .map(|(_, hash)| hash.clone()))
        }

        fn repair(&self, source: &Path, earlier: &Earlier) -> Result<Sync> {
            repair(source, earlier, &Version::new(0, 1, 58), &|version| {
                self.lookup(version)
            })
        }
    }

    /// The CLI a release on `version` published, kept beside `dir`'s CLI
    /// folder, and a watched copy of it, which leaves `ran` behind when run.
    fn published_cli(dir: &Path, version: &str) -> (PathBuf, PathBuf) {
        let ran = dir.join("ran");
        let release = dir.join(format!("release-{version}"));
        watched_cli(&release, version, &ran);
        (release, ran)
    }

    /// [setup_earlier], with the installed CLI the release's watched CLI.
    fn earlier_release(installed: &str) -> (tempfile::TempDir, PathBuf, PathBuf, Releases) {
        let (dir, source, target) = setup_earlier(installed, "0.1.58");
        let (release, _) = published_cli(dir.path(), installed);
        fs::copy(&release, &target).unwrap();
        let releases = Releases::of(&[(installed, &release)]);
        (dir, source, target, releases)
    }

    #[test]
    fn repairs_a_published_cli_without_running_it() {
        let (dir, source, target, releases) = earlier_release("0.1.57");
        assert_eq!(sync(&source, &target).unwrap(), Sync::EarlierInstall);
        let earlier = earlier_install(&target).unwrap().unwrap();
        assert_eq!(earlier.path(), target);
        assert_eq!(
            releases.repair(&source, &earlier).unwrap(),
            Sync::Updated {
                from: Version::new(0, 1, 57),
                to: Version::new(0, 1, 58)
            }
        );
        assert!(
            !dir.path().join("ran").exists(),
            "the installed CLI was run"
        );
        assert_eq!(fs::read(&target).unwrap(), fs::read(&source).unwrap());
        // Recorded now, so later updates bring it along without asking.
        assert_eq!(
            fs::read_to_string(target.with_file_name(RECORD)).unwrap(),
            record_line(&target, "0.1.58")
        );
        let newer = target.with_file_name("newer");
        cli(&newer, "0.1.59");
        assert!(matches!(
            sync(&newer, &target).unwrap(),
            Sync::Updated { .. }
        ));
    }

    #[test]
    fn a_repair_leaves_a_cli_no_release_published_without_running_it() {
        // Someone's own CLI, saying 0.1.57, beside a genuine older hub: a
        // release on 0.1.57 published other bytes.
        let (dir, source, target) = setup_earlier("0.1.57", "0.1.58");
        let release = dir.path().join("release");
        cli(&release, "0.1.57");
        let releases = Releases::of(&[("0.1.57", &release)]);
        let ran = dir.path().join("ran");
        watched_cli(&target, "0.1.57", &ran);
        let before = fs::read(&target).unwrap();
        let earlier = earlier_install(&target).unwrap().unwrap();
        assert_eq!(
            releases.repair(&source, &earlier).unwrap(),
            Sync::NotOurs("it is not the CLI a Threadlane release published")
        );
        assert_eq!(fs::read(&target).unwrap(), before);
        assert!(!ran.exists(), "a CLI no release published was run");
        assert!(!target.with_file_name(RECORD).exists());
        assert!(!target.with_file_name(LOCK).exists());
    }

    #[test]
    fn a_repair_never_downgrades() {
        // On this build: adopted, and left on it.
        let (_dir, source, target, releases) = earlier_release("0.1.58");
        let before = fs::read(&target).unwrap();
        let earlier = earlier_install(&target).unwrap().unwrap();
        assert_eq!(releases.repair(&source, &earlier).unwrap(), Sync::Current);
        assert_eq!(fs::read(&target).unwrap(), before);
        assert_eq!(
            fs::read_to_string(target.with_file_name(RECORD)).unwrap(),
            record_line(&target, "0.1.58")
        );
        // Newer than this build: no release up to it is checked, so it is
        // left as it is.
        let (_dir, source, target, releases) = earlier_release("0.1.59");
        let before = fs::read(&target).unwrap();
        let earlier = earlier_install(&target).unwrap().unwrap();
        assert!(matches!(
            releases.repair(&source, &earlier).unwrap(),
            Sync::NotOurs(_)
        ));
        assert_eq!(fs::read(&target).unwrap(), before);
        assert_eq!(releases.lookups.get(), 0);
        assert!(!target.with_file_name(RECORD).exists());
    }

    #[test]
    fn a_repair_acts_only_on_the_file_the_user_was_asked_about() {
        let (dir, source, target, releases) = earlier_release("0.1.57");
        let earlier = earlier_install(&target).unwrap().unwrap();
        // Swapped for another file with the very same bytes, then for
        // other bytes, while the dialog was open.
        let copy = dir.path().join("copy");
        fs::copy(&target, &copy).unwrap();
        fs::rename(&copy, &target).unwrap();
        let swapped = fs::read(&target).unwrap();
        assert_eq!(
            releases.repair(&source, &earlier).unwrap(),
            Sync::NotOurs(CHANGED_SINCE_ASKED)
        );
        cli(&target, "0.1.40");
        assert_eq!(
            releases.repair(&source, &earlier).unwrap(),
            Sync::NotOurs(CHANGED_SINCE_ASKED)
        );
        assert_ne!(fs::read(&target).unwrap(), swapped);
        assert_eq!(releases.lookups.get(), 0);
        assert!(!dir.path().join("ran").exists());
        assert!(!target.with_file_name(RECORD).exists());
        // Linked, or the hub gone: left as well.
        let (dir, source, target, releases) = earlier_release("0.1.57");
        let earlier = earlier_install(&target).unwrap().unwrap();
        let real = dir.path().join("real");
        fs::rename(&target, &real).unwrap();
        std::os::unix::fs::symlink(&real, &target).unwrap();
        assert_eq!(
            releases.repair(&source, &earlier).unwrap(),
            Sync::NotOurs(CHANGED_SINCE_ASKED)
        );
        assert!(earlier_install(&target).unwrap().is_none());
        fs::remove_file(&target).unwrap();
        fs::rename(&real, &target).unwrap();
        fs::remove_file(target.with_file_name("threadlane-hub")).unwrap();
        assert!(earlier_install(&target).unwrap().is_none());
    }

    #[test]
    fn a_repair_that_cannot_check_the_release_changes_nothing() {
        let (_dir, source, target, mut releases) = earlier_release("0.1.57");
        releases.offline = true;
        let before = fs::read(&target).unwrap();
        let earlier = earlier_install(&target).unwrap().unwrap();
        assert!(releases.repair(&source, &earlier).is_err());
        assert_eq!(fs::read(&target).unwrap(), before);
        assert!(!target.with_file_name(RECORD).exists());
    }

    #[test]
    fn a_repair_of_a_cli_recorded_since_syncs_it() {
        let (_dir, source, target, releases) = earlier_release("0.1.57");
        let earlier = earlier_install(&target).unwrap().unwrap();
        fs::write(
            target.with_file_name(RECORD),
            record_line(&target, "0.1.57"),
        )
        .unwrap();
        assert!(matches!(
            releases.repair(&source, &earlier).unwrap(),
            Sync::Updated { .. }
        ));
        assert_eq!(releases.lookups.get(), 0);
    }

    #[test]
    fn finds_the_versions_written_in_a_cli() {
        let found = versions_in(b"\0threadlane0.1.58s1.4.1\x01 1.2.3.4 9.9 v0.1.2 0.1.58\n0.1.");
        assert_eq!(
            found,
            vec![
                Version::new(0, 1, 58),
                Version::new(1, 4, 1),
                Version::new(0, 1, 2),
            ]
        );
    }

    #[test]
    fn updates_from_a_source_that_cannot_run_where_it_is() {
        // As a package unpacked in a temporary folder mounted without
        // execution: only the copy staged beside the CLI is run.
        let (_dir, source, target) = setup("0.1.57", "0.1.58");
        fs::set_permissions(&source, Permissions::from_mode(0o644)).unwrap();
        assert!(version(&source).is_none());
        assert_eq!(
            sync(&source, &target).unwrap(),
            Sync::Updated {
                from: Version::new(0, 1, 57),
                to: Version::new(0, 1, 58)
            }
        );
        assert_eq!(fs::read(&target).unwrap(), fs::read(&source).unwrap());
        assert_eq!(sync(&source, &target).unwrap(), Sync::Current);
    }

    #[test]
    fn says_whether_a_recorded_cli_may_need_a_newer_build() {
        let (dir, _source, target) = setup("0.1.57", "0.1.58");
        let ran = dir.path().join("ran");
        assert!(may_update(&target, &Version::new(0, 1, 58)).unwrap());
        assert!(!may_update(&target, &Version::new(0, 1, 57)).unwrap());
        assert!(!may_update(&target, &Version::new(0, 1, 56)).unwrap());
        // Recorded without a version: worth a look, and [sync] decides.
        fs::write(target.with_file_name(RECORD), record_line(&target, "-")).unwrap();
        assert!(may_update(&target, &Version::new(0, 1, 58)).unwrap());
        // Changed since it was recorded, or never recorded: no.
        watched_cli(&target, "0.1.40", &ran);
        assert!(!may_update(&target, &Version::new(0, 1, 58)).unwrap());
        fs::remove_file(target.with_file_name(RECORD)).unwrap();
        assert!(!may_update(&target, &Version::new(0, 1, 58)).unwrap());
        assert!(!ran.exists());
    }

    #[test]
    fn lists_the_default_cli_then_each_listed_folder_once() {
        let home = Path::new("/Users/a");
        assert_eq!(
            targets(
                home,
                "/opt/tl/bin\nrelative/bin\n\n/opt/tl/bin\n/Users/a/.local/bin\n"
            ),
            [
                PathBuf::from("/Users/a/.local/bin/threadlane"),
                PathBuf::from("/opt/tl/bin/threadlane"),
            ]
        );
        assert_eq!(
            targets(home, ""),
            [PathBuf::from("/Users/a/.local/bin/threadlane")]
        );
    }

    #[test]
    fn registers_a_chosen_folder_once_beside_the_installers_list() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        let custom = dir.path().join("opt/bin");
        fs::create_dir_all(&custom).unwrap();
        let list = home.join(DIRS);
        fs::create_dir_all(list.parent().unwrap()).unwrap();
        // An installer listed another folder, without a final line break.
        fs::write(&list, "/srv/tl/bin").unwrap();
        // Chosen through a path with `..`: listed by its resolved path.
        register(&home, &custom.join("../bin")).unwrap();
        register(&home, &custom).unwrap();
        let resolved = fs::canonicalize(&custom).unwrap();
        assert_eq!(
            fs::read_to_string(&list).unwrap(),
            format!("/srv/tl/bin\n{}\n", resolved.display())
        );
        assert_eq!(
            targets(&home, &fs::read_to_string(&list).unwrap()),
            [
                home.join(".local/bin").join(CLI),
                PathBuf::from("/srv/tl/bin").join(CLI),
                resolved.join(CLI),
            ]
        );
        // A first registration makes the list.
        let fresh = dir.path().join("fresh");
        register(&fresh, &custom).unwrap();
        assert_eq!(
            fs::read_to_string(fresh.join(DIRS)).unwrap(),
            format!("{}\n", resolved.display())
        );
    }

    #[test]
    fn makes_no_lock_where_no_installer_recorded_a_cli() {
        let (_dir, source, target) = setup("0.1.57", "0.1.58");
        fs::remove_file(target.with_file_name(RECORD)).unwrap();
        assert!(matches!(sync(&source, &target).unwrap(), Sync::NotOurs(_)));
        assert!(!target.with_file_name(LOCK).exists());
    }

    /// Set for a copy of this test binary run as another app process.
    const CHILD: &str = "THREADLANE_CLI_TEST_CHILD";

    /// Starts this test binary again as another process running
    /// [child_process] with `args`.
    fn child(args: &[&Path]) -> std::process::Child {
        Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "cli::tests::child_process",
                "--nocapture",
                "--test-threads=1",
            ])
            .env(CHILD, std::env::join_paths(args).unwrap())
            .stdout(Stdio::null())
            .spawn()
            .unwrap()
    }

    fn wait_for(path: &Path) {
        let deadline = Instant::now() + Duration::from_secs(30);
        while !path.exists() {
            assert!(
                Instant::now() < deadline,
                "{} never appeared",
                path.display()
            );
            thread::sleep(Duration::from_millis(10));
        }
    }

    /// As another process: `sync <source> <target>`, or, given a third and
    /// fourth path, take the lock, say so by creating the third, wait for the
    /// fourth, then sync while still holding it.
    #[test]
    fn child_process() {
        let Some(args) = std::env::var_os(CHILD) else {
            return;
        };
        let args: Vec<PathBuf> = std::env::split_paths(&args).collect();
        let (source, target) = (&args[0], &args[1]);
        if let [_, _, ready, go] = &args[..] {
            let dir = target.parent().unwrap();
            let _lock = lock(dir).unwrap();
            fs::write(ready, "").unwrap();
            wait_for(go);
            locked_sync(source, target, dir, &dir.join(RECORD), None).unwrap();
        } else {
            sync(source, target).unwrap();
        }
    }

    #[test]
    fn waits_for_another_process_updating_the_same_cli() {
        let (dir, source, target) = setup("0.1.57", "0.1.58");
        let newer = dir.path().join("newer");
        cli(&newer, "0.1.59");
        let (ready, go) = (dir.path().join("ready"), dir.path().join("go"));
        let mut other = child(&[&newer, &target, &ready, &go]);
        wait_for(&ready);
        // The other process holds the lock: this sync waits for it rather
        // than act on a record it may be changing.
        let waiting = thread::spawn({
            let target = target.clone();
            move || sync(&source, &target).unwrap()
        });
        thread::sleep(Duration::from_millis(300));
        assert!(!waiting.is_finished());
        fs::write(&go, "").unwrap();
        assert!(other.wait().unwrap().success());
        // It then finds the other process's newer CLI and leaves both it
        // and the record that names it as they are.
        assert_eq!(waiting.join().unwrap(), Sync::Current);
        assert_eq!(fs::read(&target).unwrap(), fs::read(&newer).unwrap());
        assert_eq!(
            fs::read_to_string(target.with_file_name(RECORD)).unwrap(),
            record_line(&target, "0.1.59")
        );
    }

    #[test]
    fn processes_syncing_together_leave_a_record_of_the_installed_cli() {
        for _ in 0..3 {
            let (dir, _source, target) = setup("0.1.57", "0.1.58");
            let sources: Vec<PathBuf> = (58..62)
                .map(|patch| {
                    let source = dir.path().join(format!("bundled-{patch}"));
                    cli(&source, &format!("0.1.{patch}"));
                    source
                })
                .collect();
            let children: Vec<_> = sources
                .iter()
                .map(|source| child(&[source, &target]))
                .collect();
            for mut process in children {
                assert!(process.wait().unwrap().success());
            }
            // Whichever order they ran in, the newest build won and the
            // record names exactly the file in place.
            assert_eq!(fs::read(&target).unwrap(), fs::read(&sources[3]).unwrap());
            assert_eq!(
                fs::read_to_string(target.with_file_name(RECORD)).unwrap(),
                record_line(&target, "0.1.61")
            );
        }
    }

    #[test]
    fn reads_record_lines() {
        let installed = Print {
            hash: "abc".into(),
            id: Id { dev: 1, ino: 2 },
        };
        assert_eq!(entry("abc 0.1.58 1:2", &installed), Some("0.1.58"));
        assert_eq!(entry("abc - 1:2", &installed), Some(""));
        assert_eq!(entry("abd 0.1.58 1:2", &installed), None);
        // The same bytes in another file, or with no file named, are not it.
        assert_eq!(entry("abc 0.1.58 1:3", &installed), None);
        assert_eq!(entry("abc 0.1.58", &installed), None);
        assert_eq!(entry("abc 0.1.58 x", &installed), None);
        assert_eq!(entry("", &installed), None);
    }

    #[test]
    fn reads_the_cli_version_line() {
        assert_eq!(
            parse_version("threadlane 0.1.58\n"),
            Some(Version::new(0, 1, 58))
        );
        assert_eq!(parse_version("threadlane-hub 0.1.58 abc"), None);
        assert_eq!(parse_version("threadlane"), None);
    }
}
