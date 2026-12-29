//! One service per computer, hosting every space on it
//! (docs/one-hub-per-machine.md §2.4, §2.7).
//!
//! The primary runs one service. It keeps a registry of its spaces in
//! `spaces.toml` under its home, and runs one [`Hub`] per space in one
//! process: each space keeps its own directory, database, key, socket and
//! endpoint, exactly as a hub directory does today, so nothing on disk moves
//! when a hub directory is adopted. A space that fails is restarted with
//! backoff while the others keep running.
//!
//! `threadlane-hub --data-dir DIR run` runs a service whose only space is
//! `DIR`, configured by its `hub.toml` alone, which behaves as before: a
//! failure ends the process.

use std::fs::{File, OpenOptions};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use anyhow::Context;
use serde::{Deserialize, Serialize};
use tokio::sync::watch;
use tokio::task::JoinSet;
use tracing::Instrument as _;

use crate::DirLock;
use crate::config::{
    CONFIG_FILE, DATABASE_FILE, DataDir, HubConfig, MACHINE_CONFIG_FILE, SPACE_CONFIG_FILE,
    merge_tables, read_table, split_legacy,
};
use crate::node::{Hub, keep_awake, until_stopped};
use crate::updater::HubUpdates;
use threadlane_runner::SlotPool;

/// The registry of the service's spaces, in its home.
pub const REGISTRY_FILE: &str = "spaces.toml";
/// The lock that keeps a second service off the same home.
pub const SERVICE_LOCK_FILE: &str = "service.lock";
/// Where new spaces get their directories, under the home.
pub const SPACES_DIR: &str = "spaces";
/// Where a worker's new memberships get their directories, under the home.
pub const MEMBERSHIPS_DIR: &str = "memberships";
/// What an adopted directory's `hub.toml` is renamed to, so a downgrade can
/// put it back.
pub const ADOPTED_CONFIG_FILE: &str = "hub.toml.adopted";

/// The first wait before a failed space starts again.
const RESTART_BACKOFF_MIN: Duration = Duration::from_secs(1);
/// The longest wait before a failed space starts again.
const RESTART_BACKOFF_MAX: Duration = Duration::from_secs(60);
/// A space that ran this long before failing starts again after the
/// shortest wait.
const RESTART_HEALTHY_AFTER: Duration = Duration::from_secs(300);

/// The service's home directory and the paths in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Home {
    root: PathBuf,
}

impl Home {
    /// The home at `root`. Touches nothing on disk.
    #[must_use]
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// `$THREADLANE_HOME`, or the platform's data directory: `~/Library/Application
    /// Support/Threadlane` on macOS, `$XDG_DATA_HOME/threadlane` or
    /// `~/.local/share/threadlane` elsewhere.
    ///
    /// # Errors
    ///
    /// Fails if neither `$THREADLANE_HOME` nor `$HOME` is set.
    pub fn from_env() -> anyhow::Result<Self> {
        if let Some(root) = std::env::var_os("THREADLANE_HOME").filter(|root| !root.is_empty()) {
            return Ok(Self::new(root));
        }
        let home = std::env::var_os("HOME")
            .filter(|home| !home.is_empty())
            .map(PathBuf::from)
            .context("set THREADLANE_HOME or HOME to find the service's home")?;
        if cfg!(target_os = "macos") {
            return Ok(Self::new(
                home.join("Library/Application Support/Threadlane"),
            ));
        }
        let data = std::env::var_os("XDG_DATA_HOME")
            .filter(|data| !data.is_empty())
            .map_or_else(|| home.join(".local/share"), PathBuf::from);
        Ok(Self::new(data.join("threadlane")))
    }

    /// The directory itself.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The machine configuration, `threadlane.toml`.
    #[must_use]
    pub fn machine_config(&self) -> PathBuf {
        self.root.join(MACHINE_CONFIG_FILE)
    }

    /// The registry, `spaces.toml`.
    #[must_use]
    pub fn registry(&self) -> PathBuf {
        self.root.join(REGISTRY_FILE)
    }

    /// The service's lock file.
    #[must_use]
    pub fn lock(&self) -> PathBuf {
        self.root.join(SERVICE_LOCK_FILE)
    }

    /// Where new spaces get their directories.
    #[must_use]
    pub fn spaces_dir(&self) -> PathBuf {
        self.root.join(SPACES_DIR)
    }

    /// Where `threadlane worker join` makes membership directories.
    #[must_use]
    pub fn memberships_dir(&self) -> PathBuf {
        self.root.join(MEMBERSHIPS_DIR)
    }

    /// A registered membership's directory.
    #[must_use]
    pub fn membership_dir(&self, membership: &RegisteredMembership) -> DataDir {
        DataDir::new(self.root.join(&membership.path))
    }

    /// A registered space's directory: its path as written, under the home
    /// when it is relative.
    #[must_use]
    pub fn space_dir(&self, space: &RegisteredSpace) -> DataDir {
        DataDir::new(self.root.join(&space.path))
    }
}

/// One space in the registry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegisteredSpace {
    /// A random identifier that never changes, unlike the name.
    pub uid: String,
    /// What the space is called on this computer's command line.
    pub name: String,
    /// The space's directory: relative to the home for a space the service
    /// made, absolute for one adopted in place.
    pub path: PathBuf,
}

/// One of a worker's memberships in the registry: today's worker data
/// directory, enrolled in one space of the primary (§2.5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegisteredMembership {
    /// A random identifier, also the directory's name for one made here.
    pub id: String,
    /// The membership's directory: relative to the home for one made by
    /// `threadlane worker join`, absolute for one adopted in place.
    pub path: PathBuf,
}

/// The contents of `spaces.toml`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Registry {
    /// The spaces, in the order they were added.
    #[serde(default, rename = "space")]
    pub spaces: Vec<RegisteredSpace>,
    /// A worker's memberships. A computer holds spaces or memberships,
    /// never both: it is the primary or a worker.
    #[serde(default, rename = "membership", skip_serializing_if = "Vec::is_empty")]
    pub memberships: Vec<RegisteredMembership>,
}

impl Registry {
    /// Reads the registry in `home`, or an empty one if there is none.
    ///
    /// # Errors
    ///
    /// Fails if the file cannot be read or parsed, or names a space twice.
    pub fn load(home: &Home) -> anyhow::Result<Self> {
        let path = home.registry();
        let registry: Self = match std::fs::read_to_string(&path) {
            Ok(text) => {
                toml::from_str(&text).with_context(|| format!("invalid {}", path.display()))?
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Self::default(),
            Err(error) => return Err(error).with_context(|| format!("reading {}", path.display())),
        };
        for (index, space) in registry.spaces.iter().enumerate() {
            let earlier = &registry.spaces[..index];
            anyhow::ensure!(
                !earlier.iter().any(|other| other.name == space.name),
                "{} names the space {:?} twice",
                path.display(),
                space.name
            );
            anyhow::ensure!(
                !earlier.iter().any(|other| other.uid == space.uid),
                "{} lists the space id {} twice",
                path.display(),
                space.uid
            );
        }
        anyhow::ensure!(
            registry.spaces.is_empty() || registry.memberships.is_empty(),
            "{} lists both spaces and worker memberships; a computer is the primary or a worker, not both",
            path.display()
        );
        Ok(registry)
    }

    /// Writes the registry to `home`, replacing the file in one step.
    ///
    /// # Errors
    ///
    /// Fails if the file cannot be written.
    pub fn save(&self, home: &Home) -> anyhow::Result<()> {
        std::fs::create_dir_all(home.root())
            .with_context(|| format!("creating {}", home.root().display()))?;
        let text = toml::to_string_pretty(self).context("writing the registry")?;
        write_replacing(&home.registry(), &text)
    }

    fn ensure_primary(&self) -> anyhow::Result<()> {
        anyhow::ensure!(
            self.memberships.is_empty(),
            "this computer is a worker of another primary; a computer is the primary or a worker, not both"
        );
        Ok(())
    }

    fn ensure_worker(&self) -> anyhow::Result<()> {
        anyhow::ensure!(
            self.spaces.is_empty(),
            "this computer is a primary with spaces of its own; workers join it from other computers"
        );
        Ok(())
    }

    /// The space called `name`.
    #[must_use]
    pub fn find(&self, name: &str) -> Option<&RegisteredSpace> {
        self.spaces.iter().find(|space| space.name == name)
    }
}

/// Writes `text` to `path` through a temporary file and a rename, so a reader
/// never sees half a file.
fn write_replacing(path: &Path, text: &str) -> anyhow::Result<()> {
    let temporary = path.with_extension("toml.tmp");
    std::fs::write(&temporary, text).with_context(|| format!("writing {}", temporary.display()))?;
    std::fs::rename(&temporary, path).with_context(|| format!("writing {}", path.display()))
}

fn check_space_name(name: &str) -> anyhow::Result<()> {
    anyhow::ensure!(
        !name.trim().is_empty() && name.trim() == name,
        "a space's name must not be empty or start or end with a space"
    );
    Ok(())
}

/// Makes a new, empty space called `name` under the home's `spaces/`
/// directory and registers it. The service starts it the next time it starts.
///
/// # Errors
///
/// Fails if the name is empty or taken, or the files cannot be written.
pub fn new_space(home: &Home, name: &str) -> anyhow::Result<RegisteredSpace> {
    check_space_name(name)?;
    let mut registry = Registry::load(home)?;
    registry.ensure_primary()?;
    anyhow::ensure!(
        registry.find(name).is_none(),
        "there is already a space called {name:?}"
    );
    let uid = uuid::Uuid::new_v4().simple().to_string();
    let path = Path::new(SPACES_DIR).join(&uid);
    let dir = home.root().join(&path);
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    let mut space = toml::Table::new();
    space.insert("name".into(), toml::Value::String(name.to_owned()));
    let mut table = toml::Table::new();
    table.insert("space".into(), toml::Value::Table(space));
    std::fs::write(dir.join(SPACE_CONFIG_FILE), toml::to_string(&table)?)
        .with_context(|| format!("writing {}", dir.join(SPACE_CONFIG_FILE).display()))?;
    let registered = RegisteredSpace {
        uid,
        name: name.to_owned(),
        path,
    };
    registry.spaces.push(registered.clone());
    registry.save(home)?;
    Ok(registered)
}

/// What adopting a hub directory did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Adopted {
    /// The registry's new entry.
    pub space: RegisteredSpace,
    /// Machine-level tables of the old `hub.toml` that `threadlane.toml`
    /// already set differently, so the space now uses the machine's.
    pub overridden: Vec<String>,
}

/// Registers the hub directory `dir` as a space, in place: nothing in it
/// moves, so its clients, workers and worktrees keep working. Its `hub.toml`
/// is split: the space-level tables go to `space.toml`, the machine-level
/// ones to `threadlane.toml` where that doesn't set them already, and the old
/// file is kept as `hub.toml.adopted`.
///
/// # Errors
///
/// Fails if a hub process is using the directory, it holds no hub database,
/// it is already registered, the name is taken, or a file cannot be written.
pub fn adopt_space(home: &Home, dir: &Path, name: Option<&str>) -> anyhow::Result<Adopted> {
    let dir = std::path::absolute(dir).with_context(|| format!("finding {}", dir.display()))?;
    let data_dir = DataDir::new(&dir);
    anyhow::ensure!(
        data_dir.database().is_file(),
        "{} holds no hub database ({DATABASE_FILE})",
        dir.display()
    );
    // Held until the files are rewritten, so no hub starts in between.
    let _lock = DirLock::acquire(&data_dir).map_err(|_| {
        anyhow::anyhow!(
            "Stop the hub running in {} first, then adopt it",
            dir.display()
        )
    })?;
    let mut registry = Registry::load(home)?;
    registry.ensure_primary()?;
    let canonical = std::fs::canonicalize(&dir)?;
    for space in &registry.spaces {
        let registered = home.root().join(&space.path);
        anyhow::ensure!(
            std::fs::canonicalize(&registered).ok().as_ref() != Some(&canonical),
            "{} is already the space {:?}",
            dir.display(),
            space.name
        );
    }
    let legacy = read_table(&dir.join(CONFIG_FILE))?;
    let existing_space = read_table(&dir.join(SPACE_CONFIG_FILE))?;
    let (mut space_table, machine_table) = legacy.map(split_legacy).unwrap_or_default();
    if let Some(existing) = existing_space {
        merge_tables(&mut space_table, existing);
    }
    let name = match name {
        Some(name) => name.to_owned(),
        None => space_table
            .get("space")
            .and_then(|space| space.get("name"))
            .and_then(toml::Value::as_str)
            .map_or_else(|| HubConfig::default().space.name, str::to_owned),
    };
    check_space_name(&name)?;
    anyhow::ensure!(
        registry.find(&name).is_none(),
        "there is already a space called {name:?}; adopt it under another name"
    );

    // Check the result loads before anything is written.
    let mut machine = read_table(&home.machine_config())?.unwrap_or_default();
    let mut overridden = Vec::new();
    for (key, value) in &machine_table {
        match machine.get(key) {
            None => {
                machine.insert(key.clone(), value.clone());
            }
            Some(existing) if existing == value => {}
            Some(_) => overridden.push(key.clone()),
        }
    }
    let mut check = machine.clone();
    merge_tables(&mut check, space_table.clone());
    let _: HubConfig = toml::Value::Table(check)
        .try_into()
        .context("the adopted configuration would not load")?;

    std::fs::create_dir_all(home.root())
        .with_context(|| format!("creating {}", home.root().display()))?;
    if !machine_table.is_empty() {
        write_replacing(&home.machine_config(), &toml::to_string(&machine)?)?;
    }
    std::fs::write(dir.join(SPACE_CONFIG_FILE), toml::to_string(&space_table)?)
        .with_context(|| format!("writing {}", dir.join(SPACE_CONFIG_FILE).display()))?;
    if dir.join(CONFIG_FILE).exists() {
        std::fs::rename(dir.join(CONFIG_FILE), dir.join(ADOPTED_CONFIG_FILE))
            .with_context(|| format!("renaming {}", dir.join(CONFIG_FILE).display()))?;
    }
    let space = RegisteredSpace {
        uid: uuid::Uuid::new_v4().simple().to_string(),
        name,
        path: dir,
    };
    registry.spaces.push(space.clone());
    registry.save(home)?;
    Ok(Adopted { space, overridden })
}

/// Has the service run the space in `dir`, under `name`, where it is: the
/// desktop app's spaces stay in the folders it made. A folder already
/// registered is left as it is; one with a hub database is adopted; an empty
/// one becomes a new space.
///
/// # Errors
///
/// This computer is a worker, the name is taken by another space, or a hub
/// still runs in the folder.
pub fn serve_folder(home: &Home, dir: &Path, name: &str) -> anyhow::Result<RegisteredSpace> {
    let dir = std::path::absolute(dir).with_context(|| format!("finding {}", dir.display()))?;
    let mut registry = Registry::load(home)?;
    registry.ensure_primary()?;
    if let Ok(canonical) = std::fs::canonicalize(&dir)
        && let Some(space) = registry.spaces.iter().find(|space| {
            std::fs::canonicalize(home.root().join(&space.path))
                .ok()
                .as_ref()
                == Some(&canonical)
        })
    {
        return Ok(space.clone());
    }
    if DataDir::new(&dir).database().is_file() {
        return adopt_space(home, &dir, Some(name)).map(|adopted| adopted.space);
    }
    check_space_name(name)?;
    anyhow::ensure!(
        registry.find(name).is_none(),
        "there is already a space called {name:?}"
    );
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    let mut space = toml::Table::new();
    space.insert("name".into(), toml::Value::String(name.to_owned()));
    let mut table = toml::Table::new();
    table.insert("space".into(), toml::Value::Table(space));
    std::fs::write(dir.join(SPACE_CONFIG_FILE), toml::to_string(&table)?)
        .with_context(|| format!("writing {}", dir.join(SPACE_CONFIG_FILE).display()))?;
    let registered = RegisteredSpace {
        uid: uuid::Uuid::new_v4().simple().to_string(),
        name: name.to_owned(),
        path: dir,
    };
    registry.spaces.push(registered.clone());
    registry.save(home)?;
    Ok(registered)
}

/// Joins a space of the primary as a worker with the worker code `code`:
/// a new membership directory under the home, with its own key (§2.5). A
/// running service starts it within a few seconds.
///
/// # Errors
///
/// This computer has spaces of its own, the code is not a worker code, or
/// the space refuses it. A join whose answer was lost stays registered as
/// pending, and the service confirms it when it starts it.
pub async fn join_as_worker(home: &Home, code: &str) -> anyhow::Result<RegisteredMembership> {
    Registry::load(home)?.ensure_worker()?;
    let id = uuid::Uuid::new_v4().simple().to_string();
    let path = Path::new(MEMBERSHIPS_DIR).join(&id);
    let dir = DataDir::new(home.root().join(&path));
    let joined = crate::remote_runner::redeem(&dir, code).await;
    if let Err(error) = joined {
        if !crate::remote_runner::is_enrolled(&dir) {
            let _ = std::fs::remove_dir_all(dir.root());
            return Err(error);
        }
        tracing::warn!(
            error = format!("{error:#}"),
            "the join is pending; the service will confirm it"
        );
    }
    let membership = RegisteredMembership { id, path };
    let mut registry = Registry::load(home)?;
    registry.ensure_worker()?;
    registry.memberships.push(membership.clone());
    registry.save(home)?;
    Ok(membership)
}

/// Registers an existing worker data directory as a membership, where it
/// is. Its key and enrollment are kept, so the space still admits it.
///
/// # Errors
///
/// This computer has spaces, the directory is not an enrolled worker, a
/// worker process still runs in it, or it is registered already.
pub fn adopt_worker(home: &Home, dir: &Path) -> anyhow::Result<RegisteredMembership> {
    let dir = std::path::absolute(dir).with_context(|| format!("finding {}", dir.display()))?;
    let data_dir = DataDir::new(&dir);
    anyhow::ensure!(
        !data_dir.database().exists(),
        "{} is a hub's directory; adopt it with `threadlane space adopt`",
        dir.display()
    );
    anyhow::ensure!(
        crate::remote_runner::is_enrolled(&data_dir),
        "{} holds no worker enrollment",
        dir.display()
    );
    let _lock = DirLock::acquire(&data_dir).map_err(|_| {
        anyhow::anyhow!(
            "Stop the worker running in {} first, then adopt it",
            dir.display()
        )
    })?;
    let mut registry = Registry::load(home)?;
    registry.ensure_worker()?;
    let canonical = std::fs::canonicalize(&dir)?;
    anyhow::ensure!(
        !registry.memberships.iter().any(|membership| {
            std::fs::canonicalize(home.membership_dir(membership).root())
                .ok()
                .as_ref()
                == Some(&canonical)
        }),
        "{} is already a membership of this worker",
        dir.display()
    );
    let membership = RegisteredMembership {
        id: uuid::Uuid::new_v4().simple().to_string(),
        path: canonical,
    };
    registry.memberships.push(membership.clone());
    registry.save(home)?;
    Ok(membership)
}

/// Takes the membership `id` out of the registry; a running service stops
/// it. Its directory stays, still enrolled, and the space keeps the
/// machine until it is removed there.
///
/// # Errors
///
/// No such membership, or the registry can't be written.
pub fn leave_membership(home: &Home, id: &str) -> anyhow::Result<RegisteredMembership> {
    let mut registry = Registry::load(home)?;
    let index = registry
        .memberships
        .iter()
        .position(|membership| membership.id == id || membership.id.starts_with(id))
        .with_context(|| format!("no membership {id}"))?;
    let membership = registry.memberships.remove(index);
    registry.save(home)?;
    Ok(membership)
}

/// Where a space's configuration comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
enum ConfigSource {
    /// Already read, from a lone hub directory's `hub.toml`.
    Fixed(Box<HubConfig>),
    /// Read on every start: `hub.toml`, `threadlane.toml`, `space.toml`.
    Layered { machine_file: PathBuf },
}

/// One space the service runs.
#[derive(Debug, Clone, PartialEq, Eq)]
struct SpaceSpec {
    /// The registry uid, or the directory for a single hub directory.
    key: String,
    name: String,
    dir: DataDir,
    config: ConfigSource,
    /// A worker's membership rather than a space.
    membership: bool,
}

impl SpaceSpec {
    fn registered(home: &Home, space: &RegisteredSpace) -> Self {
        Self {
            key: space.uid.clone(),
            name: space.name.clone(),
            dir: home.space_dir(space),
            config: ConfigSource::Layered {
                machine_file: home.machine_config(),
            },
            membership: false,
        }
    }

    fn member(home: &Home, membership: &RegisteredMembership) -> Self {
        Self {
            key: membership.id.clone(),
            name: format!("membership {}", membership.id),
            dir: home.membership_dir(membership),
            config: ConfigSource::Layered {
                machine_file: home.machine_config(),
            },
            membership: true,
        }
    }

    fn all(home: &Home, registry: &Registry) -> Vec<Self> {
        registry
            .spaces
            .iter()
            .map(|space| Self::registered(home, space))
            .chain(
                registry
                    .memberships
                    .iter()
                    .map(|membership| Self::member(home, membership)),
            )
            .collect()
    }

    fn config(&self) -> anyhow::Result<HubConfig> {
        match &self.config {
            ConfigSource::Fixed(config) => Ok((**config).clone()),
            ConfigSource::Layered { machine_file } => {
                HubConfig::load_layered(machine_file, self.dir.root())
            }
        }
    }
}

/// The service lock, held for the life of the service.
#[derive(Debug)]
struct ServiceLock {
    file: File,
}

impl ServiceLock {
    fn acquire(home: &Home) -> anyhow::Result<Self> {
        std::fs::create_dir_all(home.root())
            .with_context(|| format!("creating {}", home.root().display()))?;
        let path = home.lock();
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&path)
            .with_context(|| format!("opening {}", path.display()))?;
        file.try_lock().map_err(|error| {
            anyhow::anyhow!(
                "another service is running from {} ({error})",
                home.root().display()
            )
        })?;
        // The pid tells `threadlane hub stop` whom to signal.
        let mut writer = &file;
        file.set_len(0)
            .and_then(|()| {
                std::io::Write::write_all(&mut writer, std::process::id().to_string().as_bytes())
            })
            .with_context(|| format!("writing {}", path.display()))?;
        Ok(Self { file })
    }
}

/// Whether a service is running from `home`, and its process id if so.
///
/// # Errors
///
/// Fails if the lock file exists but cannot be opened.
pub fn running_service(home: &Home) -> anyhow::Result<Option<u32>> {
    let path = home.lock();
    let file = match OpenOptions::new().read(true).write(true).open(&path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error).with_context(|| format!("opening {}", path.display())),
    };
    if file.try_lock().is_ok() {
        let _ = file.unlock();
        return Ok(None);
    }
    let pid = std::fs::read_to_string(&path)
        .ok()
        .and_then(|text| text.trim().parse().ok());
    Ok(Some(pid.unwrap_or(0)))
}

/// Whether some process has the hub directory `dir` open.
#[must_use]
pub fn space_in_use(dir: &DataDir) -> bool {
    match OpenOptions::new().read(true).write(true).open(dir.lock()) {
        Ok(file) => {
            if file.try_lock().is_ok() {
                let _ = file.unlock();
                false
            } else {
                true
            }
        }
        Err(_) => false,
    }
}

/// What [`remove_space`] did with the space's directory.
#[derive(Debug)]
pub struct Removed {
    pub space: RegisteredSpace,
    /// The directory, deleted when the service had made it under its home.
    pub deleted: Option<PathBuf>,
    /// The directory, left in place because it was adopted from elsewhere.
    pub kept: Option<PathBuf>,
}

/// The files of a space that move with it (docs/one-hub-per-machine.md
/// §4.2). Worktrees in `lanes/` and `workspaces/` stay where they are.
const MOVING_FILES: &[&str] = &[
    DATABASE_FILE,
    "hub.db-wal",
    "hub.db-shm",
    crate::config::KEY_FILE,
    SPACE_CONFIG_FILE,
    CONFIG_FILE,
    crate::config::IMPORTED_SKILLS_DIR,
];

/// What [`export_space`] wrote and left.
#[derive(Debug)]
pub struct Exported {
    /// The archive, readable only by you: it holds the space's key.
    pub archive: PathBuf,
    /// The space's folder, still here but no longer run by the service.
    pub folder: PathBuf,
    /// Whether worktrees stay behind in the folder.
    pub worktrees: bool,
}

/// Writes the space `name` to the archive `to` and takes it out of this
/// computer's registry, to be imported on the primary with
/// [`import_space`]. Its folder stays, worktrees included.
///
/// # Errors
///
/// No such space, the service runs it, or the archive can't be written.
pub fn export_space(home: &Home, name: &str, to: &Path) -> anyhow::Result<Exported> {
    use std::os::unix::fs::OpenOptionsExt as _;
    let mut registry = Registry::load(home)?;
    let space = registry
        .find(name)
        .cloned()
        .with_context(|| format!("no space is called {name:?}"))?;
    let dir = home.space_dir(&space);
    let _lock = DirLock::acquire(&dir).map_err(|_| {
        anyhow::anyhow!("{name} is running; stop Threadlane with `threadlane hub stop` first")
    })?;
    anyhow::ensure!(
        dir.database().is_file(),
        "{name} has never run, so there is nothing to move"
    );
    anyhow::ensure!(!to.exists(), "{} exists already", to.display());
    let files: Vec<&str> = MOVING_FILES
        .iter()
        .copied()
        .filter(|file| dir.root().join(file).exists())
        .collect();
    let archive = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(to)
        .with_context(|| format!("creating {}", to.display()))?;
    let written = std::process::Command::new("tar")
        .arg("-czf")
        .arg("-")
        .arg("-C")
        .arg(dir.root())
        .args(&files)
        .stdout(archive)
        .status()
        .context("running tar")?;
    if !written.success() {
        let _ = std::fs::remove_file(to);
        anyhow::bail!("tar could not write {}", to.display());
    }
    registry
        .spaces
        .retain(|registered| registered.uid != space.uid);
    registry.save(home)?;
    let used =
        |path: PathBuf| std::fs::read_dir(path).is_ok_and(|mut entries| entries.next().is_some());
    Ok(Exported {
        archive: to.to_path_buf(),
        folder: dir.root().to_path_buf(),
        worktrees: used(dir.lanes()) || used(dir.root().join("workspaces")),
    })
}

/// Adds the space in the archive `from`, written by [`export_space`] on
/// another computer, as a new space of this one, named `name` or its own
/// name. A running service starts it within a few seconds.
///
/// # Errors
///
/// This computer is a worker, the archive holds no space, the space is here
/// already, or the name is taken.
pub fn import_space(
    home: &Home,
    from: &Path,
    name: Option<&str>,
) -> anyhow::Result<RegisteredSpace> {
    Registry::load(home)?.ensure_primary()?;
    let uid = uuid::Uuid::new_v4().simple().to_string();
    let relative = Path::new(SPACES_DIR).join(&uid);
    let dir = DataDir::new(home.root().join(&relative));
    std::fs::create_dir_all(dir.root())
        .with_context(|| format!("creating {}", dir.root().display()))?;
    let imported =
        (|| {
            let unpacked = std::process::Command::new("tar")
                .arg("-xzf")
                .arg(from)
                .arg("-C")
                .arg(dir.root())
                .status()
                .context("running tar")?;
            anyhow::ensure!(unpacked.success(), "tar could not read {}", from.display());
            anyhow::ensure!(
                dir.database().is_file() && dir.key().is_file(),
                "{} holds no Threadlane space",
                from.display()
            );
            let key = std::fs::read(dir.key())?;
            let registry = Registry::load(home)?;
            if let Some(same) = registry.spaces.iter().find(|space| {
                std::fs::read(home.space_dir(space).key()).ok().as_ref() == Some(&key)
            }) {
                anyhow::bail!("this space is here already, as {:?}", same.name);
            }
            let adopted = adopt_space(home, dir.root(), name)?;
            // Made under the home, so `space delete` removes it like any other.
            let mut registry = Registry::load(home)?;
            let mut space = adopted.space;
            if let Some(registered) = registry
                .spaces
                .iter_mut()
                .find(|registered| registered.uid == space.uid)
            {
                registered.uid.clone_from(&uid);
                registered.path.clone_from(&relative);
                space = registered.clone();
            }
            registry.save(home)?;
            Ok(space)
        })();
    if imported.is_err() {
        let _ = std::fs::remove_dir_all(dir.root());
    }
    imported
}

/// Takes the space `name` out of the registry. A running service stops it
/// within a few seconds. A directory the service made under its home is
/// then deleted with everything in it; an adopted directory is left where
/// it is, still a valid hub directory.
///
/// # Errors
///
/// Fails if there is no such space, the registry can't be written, or the
/// directory stays in use or can't be deleted.
pub fn remove_space(home: &Home, name: &str) -> anyhow::Result<Removed> {
    let mut registry = Registry::load(home)?;
    let index = registry
        .spaces
        .iter()
        .position(|space| space.name == name)
        .with_context(|| format!("no space is called {name:?}"))?;
    let space = registry.spaces.remove(index);
    registry.save(home)?;
    let dir = home.space_dir(&space);
    let made_here = space.path.is_relative() && space.path.starts_with(SPACES_DIR);
    if !made_here {
        return Ok(Removed {
            space,
            deleted: None,
            kept: Some(dir.root().to_owned()),
        });
    }
    // The service rereads the registry every few seconds and stops it.
    let deadline = std::time::Instant::now() + REGISTRY_POLL * 15;
    while space_in_use(&dir) {
        anyhow::ensure!(
            std::time::Instant::now() < deadline,
            "{} is still in use; it is no longer registered, so delete it once the service has stopped it",
            dir.root().display()
        );
        std::thread::sleep(Duration::from_millis(200));
    }
    std::fs::remove_dir_all(dir.root())
        .with_context(|| format!("deleting {}", dir.root().display()))?;
    Ok(Removed {
        space,
        deleted: Some(dir.root().to_owned()),
        kept: None,
    })
}

impl Drop for ServiceLock {
    fn drop(&mut self) {
        if let Err(error) = self.file.unlock() {
            tracing::warn!(%error, "could not release the service lock");
        }
    }
}

/// Every space on this computer, run in one process.
#[derive(Debug)]
pub struct Service {
    spaces: Vec<SpaceSpec>,
    keep_awake: bool,
    /// Task slots shared by every space's runner, when there are several.
    slots: Option<SlotPool>,
    restart_failed: bool,
    /// The home whose registry is watched for spaces added or removed while
    /// the service runs.
    home: Option<Home>,
    _lock: Option<ServiceLock>,
}

impl Service {
    /// A service whose only space is the hub directory `data_dir`, read with
    /// `config` from its `hub.toml`: what `threadlane-hub --data-dir DIR run`
    /// runs. A failure ends it, as it ended the hub before.
    #[must_use]
    pub fn single(data_dir: DataDir, config: HubConfig) -> Self {
        let name = config.space.name.clone();
        Self {
            keep_awake: config.power.keep_awake,
            spaces: vec![SpaceSpec {
                key: data_dir.root().display().to_string(),
                membership: false,
                name,
                dir: data_dir,
                config: ConfigSource::Fixed(Box::new(config)),
            }],
            slots: None,
            restart_failed: false,
            home: None,
            _lock: None,
        }
    }

    /// The service for `home`: every space in its registry, configured by
    /// `threadlane.toml` and each space's own files. Holds the home's lock,
    /// so only one service runs from it.
    ///
    /// # Errors
    ///
    /// Fails if another service holds the lock, or the registry or the
    /// machine configuration cannot be read.
    pub fn open(home: &Home) -> anyhow::Result<Self> {
        let lock = ServiceLock::acquire(home)?;
        let machine = HubConfig::load_machine(&home.machine_config())?;
        let registry = Registry::load(home)?;
        let spaces = SpaceSpec::all(home, &registry);
        let slots = usize::try_from(machine.runner.max_parallel).unwrap_or(usize::MAX);
        Ok(Self {
            spaces,
            slots: Some(SlotPool::new(slots)),
            keep_awake: machine.power.keep_awake,
            restart_failed: true,
            home: Some(home.clone()),
            _lock: Some(lock),
        })
    }

    /// The names of the spaces this service runs.
    #[must_use]
    pub fn space_names(&self) -> Vec<&str> {
        self.spaces
            .iter()
            .map(|space| space.name.as_str())
            .collect()
    }

    /// Runs every space until `shutdown` completes.
    ///
    /// # Errors
    ///
    /// Fails if a space fails and the service doesn't restart failed spaces.
    pub async fn run(self, shutdown: impl Future<Output = ()> + Send) -> anyhow::Result<()> {
        self.serve(shutdown, None).await
    }

    /// Runs every space until `shutdown` completes or an update is
    /// installed, and returns the new executable after an update.
    ///
    /// # Errors
    ///
    /// Returns the same errors as [`Self::run`].
    pub async fn run_updatable(
        self,
        shutdown: impl Future<Output = ()> + Send,
    ) -> anyhow::Result<Option<PathBuf>> {
        if !threadlane_updater::Component::Hub.available() {
            self.run(shutdown).await?;
            return Ok(None);
        }
        let (restart, installed) = watch::channel(None);
        let updates = Arc::new(HubUpdates::new(restart));
        let mut changed = installed.clone();
        self.serve(
            async {
                tokio::select! {
                    () = shutdown => {}
                    _ = changed.changed() => {}
                }
            },
            Some(updates),
        )
        .await?;
        Ok(installed.borrow().clone())
    }

    async fn serve(
        self,
        shutdown: impl Future<Output = ()> + Send,
        updates: Option<Arc<HubUpdates>>,
    ) -> anyhow::Result<()> {
        // One keep-awake for the whole computer, not one per space.
        let _awake = self.keep_awake.then(keep_awake).flatten();
        if self.spaces.is_empty() {
            tracing::warn!("the service has no spaces yet");
        }
        let mut running = Running {
            tasks: JoinSet::new(),
            stops: std::collections::HashMap::new(),
            updates,
            slots: self.slots.clone(),
            restart: self.restart_failed,
        };
        for space in self.spaces {
            running.start(space);
        }
        tokio::pin!(shutdown);
        let mut poll = tokio::time::interval(REGISTRY_POLL);
        poll.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut outcome = Ok(());
        loop {
            tokio::select! {
                () = &mut shutdown => break,
                _ = poll.tick(), if self.home.is_some() => {
                    if let Some(home) = &self.home {
                        running.follow_registry(home);
                    }
                }
                Some(ended) = running.tasks.join_next() => {
                    let (key, result) = flatten_ended(ended);
                    running.stops.remove(&key);
                    if self.restart_failed {
                        // Only a space taken out of the registry ends here.
                        if let Err(error) = result {
                            tracing::error!(error = format!("{error:#}"), "a removed space stopped with an error");
                        }
                    } else {
                        outcome = result;
                        break;
                    }
                }
            }
        }
        tracing::info!("service stopping");
        for stop in running.stops.values() {
            // A space that ended has dropped its receiver; the rest still listen.
            let _ = stop.send(true);
        }
        while let Some(ended) = running.tasks.join_next().await {
            outcome = outcome.and(flatten_ended(ended).1);
        }
        outcome
    }
}

/// How often a running service rereads its registry for spaces added or
/// removed by `threadlane space new`, `adopt` or `delete`.
const REGISTRY_POLL: Duration = Duration::from_secs(2);

/// The spaces a service is running.
struct Running {
    tasks: JoinSet<(String, anyhow::Result<()>)>,
    stops: std::collections::HashMap<String, watch::Sender<bool>>,
    updates: Option<Arc<HubUpdates>>,
    slots: Option<SlotPool>,
    restart: bool,
}

impl Running {
    fn start(&mut self, space: SpaceSpec) {
        let (stop, stopped) = watch::channel(false);
        let key = space.key.clone();
        self.stops.insert(key.clone(), stop);
        let span = tracing::info_span!("space", name = %space.name);
        let task = run_space(
            space,
            self.updates.clone(),
            self.slots.clone(),
            stopped,
            self.restart,
        )
        .instrument(span);
        self.tasks.spawn(async move { (key, task.await) });
    }

    /// Starts the spaces the registry gained and stops the ones it lost.
    fn follow_registry(&mut self, home: &Home) {
        let registry = match Registry::load(home) {
            Ok(registry) => registry,
            Err(error) => {
                tracing::warn!(error = format!("{error:#}"), "cannot reread the registry");
                return;
            }
        };
        let wanted = SpaceSpec::all(home, &registry);
        for (key, stop) in &self.stops {
            if !wanted.iter().any(|unit| &unit.key == key) && !*stop.borrow() {
                tracing::info!(id = %key, "removed from the registry; stopping it");
                let _ = stop.send(true);
            }
        }
        for unit in wanted {
            if !self.stops.contains_key(&unit.key) {
                tracing::info!(name = %unit.name, "added to the registry; starting it");
                self.start(unit);
            }
        }
    }
}

/// A space task's key and result: a panic is re-raised.
fn flatten_ended(
    ended: Result<(String, anyhow::Result<()>), tokio::task::JoinError>,
) -> (String, anyhow::Result<()>) {
    match ended {
        Ok(ended) => ended,
        Err(error) if error.is_panic() => std::panic::resume_unwind(error.into_panic()),
        Err(error) => (
            String::new(),
            Err(error).context("a space's task was cancelled"),
        ),
    }
}

/// Opens and serves one space until the service stops. A space that fails
/// starts again after a backoff when `restart` is set; otherwise its error
/// ends the service.
async fn run_space(
    space: SpaceSpec,
    updates: Option<Arc<HubUpdates>>,
    slots: Option<SlotPool>,
    stopped: watch::Receiver<bool>,
    restart: bool,
) -> anyhow::Result<()> {
    let mut backoff = RESTART_BACKOFF_MIN;
    loop {
        let started = tokio::time::Instant::now();
        let result = serve_space(&space, updates.clone(), slots.clone(), stopped.clone()).await;
        if *stopped.borrow() || !restart {
            return result;
        }
        let error = result
            .err()
            .unwrap_or_else(|| anyhow::anyhow!("the space stopped before the service did"));
        if started.elapsed() >= RESTART_HEALTHY_AFTER {
            backoff = RESTART_BACKOFF_MIN;
        }
        tracing::error!(
            error = format!("{error:#}"),
            retry_in_secs = backoff.as_secs(),
            dir = %space.dir.root().display(),
            "space failed; the other spaces keep running"
        );
        tokio::select! {
            () = tokio::time::sleep(backoff) => {}
            () = until_stopped(stopped.clone()) => return Ok(()),
        }
        backoff = (backoff * 2).min(RESTART_BACKOFF_MAX);
    }
}

async fn serve_space(
    space: &SpaceSpec,
    updates: Option<Arc<HubUpdates>>,
    slots: Option<SlotPool>,
    stopped: watch::Receiver<bool>,
) -> anyhow::Result<()> {
    let config = space.config()?;
    if space.membership {
        return crate::remote_runner::run_membership(
            &space.dir,
            &config,
            until_stopped(stopped),
            slots.as_ref(),
        )
        .await;
    }
    let hub = Hub::open(space.dir.clone(), config).await?;
    hub.check().await?;
    // A registered space's id is its registry uid; a lone directory gets a
    // fresh one. Either is kept if the space already has its own.
    let uid = match space.config {
        ConfigSource::Layered { .. } => space.key.clone(),
        ConfigSource::Fixed(_) => uuid::Uuid::new_v4().simple().to_string(),
    };
    hub.db.ensure_space_uid(&uid).await?;
    hub.serve_in_service(until_stopped(stopped), updates, slots)
        .await
}

#[cfg(test)]
mod tests {
    use threadlane_core::client::{HubApi, OrgRequest};
    use threadlane_transport_local::LocalClient;

    use super::*;

    /// A home whose machine config keeps every space off the network and
    /// away from real backends, as the hub's own tests do.
    fn quiet_home(root: &Path) -> Home {
        home_with_claude(root, &root.join("no-claude-here"))
    }

    /// The same quiet home, its `claude` being `claude`.
    fn home_with_claude(root: &Path, claude: &Path) -> Home {
        let home = Home::new(root.join("home"));
        std::fs::create_dir_all(home.root()).unwrap();
        std::fs::write(
            home.machine_config(),
            format!(
                "[iroh]\nlocal_discovery = false\n[power]\nkeep_awake = false\n\
                 [github]\ngh = \"/nonexistent/gh\"\n[runner]\ndebounce_secs = 0\n\
                 [backends.claude]\nprogram = {:?}\n[backends.codex]\nprogram = \"/nonexistent/codex\"\n\
                 [backends.antigravity]\nprogram = \"/nonexistent/agy\"\n[backends.opencode]\nprogram = \"/nonexistent/opencode\"\n",
                claude.display().to_string()
            ),
        )
        .unwrap();
        home
    }

    /// Makes a space and keeps its endpoint on loopback.
    fn quiet_space(home: &Home, name: &str) -> DataDir {
        let space = new_space(home, name).unwrap();
        let dir = home.space_dir(&space);
        let file = dir.root().join(SPACE_CONFIG_FILE);
        let mut text = std::fs::read_to_string(&file).unwrap();
        text.push_str("[iroh]\nbind = \"127.0.0.1:0\"\n");
        std::fs::write(file, text).unwrap();
        dir
    }

    async fn wait_for(socket: &Path, within: Duration) -> threadlane_core::client::HubInfo {
        let client = LocalClient::new(socket);
        let deadline = tokio::time::Instant::now() + within;
        loop {
            if let Ok(info) = client.info().await {
                return info;
            }
            assert!(
                tokio::time::Instant::now() < deadline,
                "nothing answered on {}",
                socket.display()
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    #[test]
    fn new_spaces_are_registered_under_the_home_and_names_are_unique() {
        let dir = tempfile::tempdir().unwrap();
        let home = Home::new(dir.path());
        let work = new_space(&home, "Work").unwrap();
        let personal = new_space(&home, "Personal").unwrap();
        assert!(work.path.starts_with(SPACES_DIR) && work.path.is_relative());
        assert_ne!(work.uid, personal.uid);
        let registry = Registry::load(&home).unwrap();
        assert_eq!(registry.spaces, [work.clone(), personal]);
        let config =
            HubConfig::load_layered(&home.machine_config(), home.space_dir(&work).root()).unwrap();
        assert_eq!(config.space.name, "Work");
        let error = new_space(&home, "Work").unwrap_err().to_string();
        assert!(error.contains("already a space"), "{error}");
        assert!(new_space(&home, " ").is_err());
    }

    #[tokio::test]
    async fn adopting_a_hub_directory_keeps_it_in_place_and_splits_its_config() {
        let dir = tempfile::tempdir().unwrap();
        let home = Home::new(dir.path().join("home"));
        let old = DataDir::new(dir.path().join("old-hub"));
        std::fs::create_dir_all(old.root()).unwrap();
        let legacy = "[space]\nname = \"Work\"\n[runner]\nmax_parallel = 3\n\
                      [iroh]\nbind = \"127.0.0.1:0\"\nlocal_discovery = false\n";
        std::fs::write(old.root().join(CONFIG_FILE), legacy).unwrap();
        let config = HubConfig::parse(legacy).unwrap();
        let hub = Hub::open(old.clone(), config.clone()).await.unwrap();

        let error = adopt_space(&home, old.root(), None)
            .unwrap_err()
            .to_string();
        assert!(error.contains("Stop the hub running"), "{error}");
        assert!(Registry::load(&home).unwrap().spaces.is_empty());
        drop(hub);

        let adopted = adopt_space(&home, old.root(), None).unwrap();
        assert_eq!(adopted.space.name, "Work");
        assert_eq!(adopted.space.path, std::path::absolute(old.root()).unwrap());
        assert!(adopted.overridden.is_empty());
        assert!(!old.root().join(CONFIG_FILE).exists());
        assert!(old.root().join(ADOPTED_CONFIG_FILE).exists());
        assert_eq!(
            HubConfig::load_layered(&home.machine_config(), old.root()).unwrap(),
            config,
            "the space reads the same settings as before"
        );
        let error = adopt_space(&home, old.root(), Some("Again"))
            .unwrap_err()
            .to_string();
        assert!(error.contains("already the space"), "{error}");
        assert!(adopt_space(&home, dir.path(), None).is_err(), "no database");
    }

    #[test]
    fn only_one_service_runs_from_a_home() {
        let dir = tempfile::tempdir().unwrap();
        let home = Home::new(dir.path());
        let first = Service::open(&home).unwrap();
        let error = Service::open(&home).unwrap_err().to_string();
        assert!(error.contains("another service"), "{error}");
        drop(first);
        Service::open(&home).expect("the lock is released when the service stops");
    }

    /// Each space's runner, drawing on the service's shared slots, claims and
    /// works the message sent to that space.
    #[cfg(unix)]
    #[tokio::test]
    async fn each_space_in_one_service_runs_its_own_messages() {
        use threadlane_core::client::UserMessage;

        let tools = tempfile::tempdir().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let claude = crate::node::tests::fake_claude(tools.path());
        let home = home_with_claude(dir.path(), &claude);
        let spaces = [quiet_space(&home, "Work"), quiet_space(&home, "Personal")];
        let service = Service::open(&home).unwrap();
        let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
        let running = service.run(async {
            let _ = stopped.await;
        });
        let client = async {
            let mut answers = Vec::new();
            for space in &spaces {
                wait_for(&space.socket(), Duration::from_secs(30)).await;
                let client = LocalClient::new(space.socket());
                client
                    .send_message(&UserMessage {
                        project: None,
                        text: "Anything new?".into(),
                        images: Vec::new(),
                        client_message_id: "m-1".into(),
                        task: None,
                    })
                    .await
                    .unwrap();
                let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
                let mut answer = None;
                while answer.is_none() && tokio::time::Instant::now() < deadline {
                    answer = client
                        .feed(0, Duration::from_millis(500))
                        .await
                        .unwrap()
                        .into_iter()
                        .find(|item| item.message.run_id.is_some())
                        .map(|item| item.message.body.to_string());
                }
                answers.push(answer);
            }
            stop.send(()).unwrap();
            answers
        };
        let (result, answers) = tokio::join!(running, client);
        result.unwrap();
        for (space, answer) in ["Work", "Personal"].into_iter().zip(answers) {
            let answer = answer.unwrap_or_else(|| panic!("{space} never answered"));
            assert!(
                answer.contains("Nothing needs saying."),
                "{space}: {answer}"
            );
        }
    }

    #[tokio::test]
    async fn two_spaces_in_one_service_share_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let home = quiet_home(dir.path());
        let work = quiet_space(&home, "Work");
        let personal = quiet_space(&home, "Personal");
        let service = Service::open(&home).unwrap();
        assert_eq!(service.space_names(), ["Work", "Personal"]);
        let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
        let running = service.run(async {
            let _ = stopped.await;
        });
        let client = async {
            let work_info = wait_for(&work.socket(), Duration::from_secs(30)).await;
            let personal_info = wait_for(&personal.socket(), Duration::from_secs(30)).await;
            let work_client = LocalClient::new(work.socket());
            let personal_client = LocalClient::new(personal.socket());
            work_client
                .org(OrgRequest::CreateProject {
                    name: "Alpha".into(),
                    description: String::new(),
                })
                .await
                .unwrap();
            let work_projects = work_client.projects().await.unwrap();
            let personal_projects = personal_client.projects().await.unwrap();
            stop.send(()).unwrap();
            (work_info, personal_info, work_projects, personal_projects)
        };
        let (result, (work_info, personal_info, work_projects, personal_projects)) =
            tokio::join!(running, client);
        result.unwrap();
        assert_eq!(work_info.space, "Work");
        assert_eq!(personal_info.space, "Personal");
        assert!(work_projects.iter().any(|project| project.name == "Alpha"));
        assert!(
            !personal_projects
                .iter()
                .any(|project| project.name == "Alpha")
        );
        assert!(!work.socket().exists() && !personal.socket().exists());
        Hub::open(work, HubConfig::default())
            .await
            .expect("the service released the space's lock");
    }

    #[tokio::test]
    async fn a_failing_space_restarts_while_the_others_keep_running() {
        let dir = tempfile::tempdir().unwrap();
        let home = quiet_home(dir.path());
        let work = quiet_space(&home, "Work");
        let broken = quiet_space(&home, "Broken");
        let good_config = std::fs::read_to_string(broken.root().join(SPACE_CONFIG_FILE)).unwrap();
        std::fs::write(
            broken.root().join(SPACE_CONFIG_FILE),
            "[runner]\nmax_parallel = 2\n",
        )
        .unwrap();
        let service = Service::open(&home).unwrap();
        let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
        let running = service.run(async {
            let _ = stopped.await;
        });
        let client = async {
            wait_for(&work.socket(), Duration::from_secs(30)).await;
            tokio::time::sleep(Duration::from_millis(200)).await;
            assert!(!broken.socket().exists(), "the broken space isn't serving");
            // Fixed while the service runs: the next restart picks it up.
            std::fs::write(broken.root().join(SPACE_CONFIG_FILE), &good_config).unwrap();
            let info = wait_for(&broken.socket(), Duration::from_secs(30)).await;
            let work_still = LocalClient::new(work.socket()).info().await;
            stop.send(()).unwrap();
            (info, work_still)
        };
        let (result, (info, work_still)) = tokio::join!(running, client);
        result.expect("a failed space doesn't fail the service");
        assert_eq!(info.space, "Broken");
        assert_eq!(work_still.unwrap().space, "Work");
    }

    #[tokio::test]
    async fn a_single_hub_directory_still_stops_on_failure() {
        let dir = tempfile::tempdir().unwrap();
        let data_dir = DataDir::new(dir.path());
        let _other = Hub::open(data_dir.clone(), HubConfig::default())
            .await
            .unwrap();
        let service = Service::single(data_dir, HubConfig::default());
        let result = tokio::time::timeout(
            Duration::from_secs(30),
            service.run(std::future::pending::<()>()),
        )
        .await
        .expect("the service stops on its own");
        let error = format!("{:#}", result.unwrap_err());
        assert!(error.contains("another hub process"), "{error}");
    }
}
