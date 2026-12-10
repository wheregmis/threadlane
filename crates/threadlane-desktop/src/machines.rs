//! Machines as the machines screen shows them (Plan.md §5.3, §11.1).

use std::collections::HashSet;

use crate::{Destination, Gap, describe};
use threadlane_client::{ClientCore, ClientError};
use threadlane_core::ids::{MachineId, RunId};
use threadlane_core::model::{Run, RunStatus};

use std::time::Duration;

use threadlane_core::backend::{
    Probe, UsageWindow, account_label, reported_usage, usable_backends,
};
use threadlane_core::model::{Agent, BackendKind, Machine, MachineStatus, WorkerPause};
use threadlane_core::time::Timestamp;

use crate::{AppState, Part, Reach, Space, When, count_form};

impl Space {
    /// Whether this membership is the runner of a hub reached over a local socket.
    #[must_use]
    pub fn is_local_machine(&self, machine: &Machine) -> bool {
        self.local_socket.is_some() && machine.is_hub
    }

    /// Active tasks on this machine, including tasks in review with an active task run.
    #[must_use]
    pub fn machine_running_tasks(&self, machine: &Machine) -> Option<usize> {
        if self.reach != Reach::Reachable
            || self.gap(Part::Machines).is_some()
            || self.gap(Part::Running).is_some()
        {
            return None;
        }
        let shared_name = self
            .machines
            .iter()
            .any(|other| other.id != machine.id && other.name == machine.name);
        let mut count = 0;
        for task in self
            .running
            .iter()
            .filter(|task| task.running_since.is_some())
        {
            if let Some(id) = task.active_machine_id {
                count += usize::from(id == machine.id);
            } else if task.machine.as_deref() == Some(machine.name.as_str()) {
                // Older hubs returned only the name of the active machine.
                if shared_name {
                    return None;
                }
                count += 1;
            }
        }
        Some(count)
    }

    /// Whether the hub takes a new task limit for `machine` now.
    #[must_use]
    pub fn limit_writable(&self, machine: &Machine) -> bool {
        self.reach == Reach::Reachable
            && self.gap(Part::Machines).is_none()
            && machine.status != MachineStatus::Revoked
            && machine.max_parallel > 0
    }

    /// Whether the hub can pause `machine` or resume it now.
    #[must_use]
    pub fn pause_writable(&self, machine: &Machine) -> bool {
        self.reach == Reach::Reachable && self.gap(Part::Machines).is_none() && is_worker(machine)
    }

    /// The machines this space lists under its own name: all but this
    /// computer's hub, which the screen shows once for every space it serves.
    pub fn other_machines(&self) -> impl Iterator<Item = &Machine> {
        self.machines
            .iter()
            .filter(|machine| !self.is_local_machine(machine))
    }
}

/// A usage reading older than this is marked stale. Runners read their
/// usage every five minutes, so this is about three missed readings.
pub const USAGE_STALE_AFTER: Duration = Duration::from_secs(15 * 60);

/// The display name of a provider.
#[must_use]
pub fn provider_name(kind: BackendKind) -> &'static str {
    match kind {
        BackendKind::Claude => "Claude",
        BackendKind::Codex => "Codex",
        BackendKind::Antigravity => "Antigravity",
        BackendKind::Opencode => "OpenCode",
    }
}

/// What is left of the tightest of `windows`, 0 to 100.
fn left_of(windows: &[UsageWindow]) -> u8 {
    windows
        .iter()
        .map(|window| 100 - window.used_percent.min(100))
        .min()
        .unwrap_or(100)
}

/// Whether a reading received at `at` is too old to trust: unknown counts
/// as old.
#[must_use]
pub fn usage_is_stale(at: Option<Timestamp>, when: &When) -> bool {
    at.is_none_or(|at| when.now.saturating_since(at) >= USAGE_STALE_AFTER)
}

/// How old a reading received at `at` is: `3 min ago`, `age unknown`.
#[must_use]
pub fn usage_age(at: Option<Timestamp>, when: &When) -> String {
    at.map_or_else(
        || "age unknown".to_owned(),
        |at| format!("{} ago", when.since(at)),
    )
}

/// One machine's last reading of an account's plan usage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsageSource {
    pub machine_id: MachineId,
    pub machine: String,
    pub status: MachineStatus,
    /// What is left of the tightest window, 0 to 100.
    pub left: u8,
    /// When the hub received it. Hubs that predate storing readings send
    /// none.
    pub reported_at: Option<Timestamp>,
}

/// One account's plan usage across the space's machines: the newest
/// reading any of them reported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderUsage {
    pub backend: BackendKind,
    pub account: Option<String>,
    /// The newest reading's windows.
    pub windows: Vec<UsageWindow>,
    /// When the hub received the newest reading.
    pub reported_at: Option<Timestamp>,
    /// Every machine reporting this account, freshest reading first.
    pub sources: Vec<UsageSource>,
    /// Every machine logged in to this account, reading or not, in machine
    /// order. More than one means they share its limits.
    pub machines: Vec<(MachineId, String)>,
    key: String,
}

impl ProviderUsage {
    /// What is left of the tightest window, 0 to 100.
    #[must_use]
    pub fn left_percent(&self) -> u8 {
        left_of(&self.windows)
    }

    /// Whether several machines draw on this one account, so no machine's
    /// number is its own.
    #[must_use]
    pub fn is_shared(&self) -> bool {
        self.machines.len() > 1
    }

    /// Whether the newest reading is too old to trust.
    #[must_use]
    pub fn is_stale(&self, when: &When) -> bool {
        usage_is_stale(self.reported_at, when)
    }
}

/// One backend's usage line on a machine's row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MachineUsage {
    pub backend: BackendKind,
    /// `Claude 62% left · 3 min ago`, or for a shared account `Claude
    /// 62% left on me@example.com, shared with mini · 3 min ago`.
    pub label: String,
    /// What is left of the tightest window, 0 to 100.
    pub left: u8,
    /// Whether the reading is too old to trust.
    pub stale: bool,
}

/// A reading of one backend on one machine.
struct Reading {
    backend: BackendKind,
    account: Option<String>,
    windows: Vec<UsageWindow>,
    reported_at: Option<Timestamp>,
}

/// The usage readings `machine` last reported: what the hub stored, or,
/// from a hub that predates storing them, what an online machine's
/// current report carries.
fn readings(machine: &Machine) -> Vec<Reading> {
    if machine.status == MachineStatus::Revoked {
        return Vec::new();
    }
    if !machine.usage.is_empty() {
        return machine
            .usage
            .iter()
            .map(|usage| Reading {
                backend: usage.backend,
                account: usage.account_label.clone(),
                windows: usage.windows.clone(),
                reported_at: Some(usage.reported_at),
            })
            .collect();
    }
    if machine.status != MachineStatus::Online {
        return Vec::new();
    }
    BackendKind::ALL
        .iter()
        .filter_map(|kind| {
            let windows = reported_usage(&machine.backends, *kind);
            (!windows.is_empty()).then(|| Reading {
                backend: *kind,
                account: machine.backends[kind.as_str()]["account_label"]
                    .as_str()
                    .map(str::to_owned),
                windows,
                reported_at: machine.last_seen,
            })
        })
        .collect()
}

/// The accounts the machines of `space` report usage for, one entry per
/// account, in backend order, each with its newest reading.
fn space_usage(space: &Space) -> Vec<ProviderUsage> {
    let mut usage: Vec<ProviderUsage> = Vec::new();
    for kind in BackendKind::ALL {
        for machine in &space.machines {
            for reading in readings(machine)
                .into_iter()
                .filter(|reading| reading.backend == *kind)
            {
                let key = account_label(*kind, reading.account.as_deref(), machine.id);
                let index = match usage
                    .iter()
                    .position(|known| known.backend == *kind && known.key == key)
                {
                    Some(index) => index,
                    None => {
                        usage.push(ProviderUsage {
                            backend: *kind,
                            account: reading.account.clone(),
                            windows: reading.windows.clone(),
                            reported_at: reading.reported_at,
                            sources: Vec::new(),
                            machines: account_machines(space, *kind, &key),
                            key,
                        });
                        usage.len() - 1
                    }
                };
                let account = &mut usage[index];
                if reading.reported_at > account.reported_at {
                    account.windows.clone_from(&reading.windows);
                    account.reported_at = reading.reported_at;
                }
                if !account.machines.iter().any(|(id, _)| *id == machine.id) {
                    account.machines.push((machine.id, machine.name.clone()));
                }
                account.sources.push(UsageSource {
                    machine_id: machine.id,
                    machine: machine.name.clone(),
                    status: machine.status,
                    left: left_of(&reading.windows),
                    reported_at: reading.reported_at,
                });
            }
        }
    }
    for account in &mut usage {
        account
            .sources
            .sort_by_key(|source| std::cmp::Reverse(source.reported_at));
    }
    usage
}

/// The machines of `space` logged in to `kind` on the account `key`.
fn account_machines(space: &Space, kind: BackendKind, key: &str) -> Vec<(MachineId, String)> {
    space
        .machines
        .iter()
        .filter(|machine| machine.status != MachineStatus::Revoked)
        .filter(|machine| {
            serde_json::from_value::<Probe>(machine.backends[kind.as_str()].clone()).is_ok_and(
                |probe| {
                    probe.usable()
                        && account_label(kind, probe.account_label.as_deref(), machine.id) == key
                },
            )
        })
        .map(|machine| (machine.id, machine.name.clone()))
        .collect()
}

/// The machine a stand-in [`account_label`] names, `1` for
/// `claude@machine-1`; `None` for a label the CLI reported.
fn fallback_machine(kind: BackendKind, label: &str) -> Option<MachineId> {
    label
        .strip_prefix(&format!("{kind}@machine-"))?
        .parse()
        .ok()
        .map(MachineId)
}

/// One model login as the machines screen lists it: once, however many
/// spaces use it, with its usage and where it is at its limit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Login {
    pub backend: BackendKind,
    /// `Claude`.
    pub provider: &'static str,
    /// `me@example.com`, or `claude@machine-1` when the CLI names none.
    pub label: String,
    /// The machines logged in to it, this computer's hub as `this computer`.
    pub machines: Vec<String>,
    /// What is left of its tightest window, when a machine has read it.
    pub left: Option<u8>,
    /// How old that reading is: `3 min ago`, `stale, 30 min ago`.
    pub read: Option<String>,
    /// Whether the reading is too old to trust.
    pub stale: bool,
    /// The spaces that use it.
    pub spaces: Vec<String>,
    /// The spaces where it is at its limit now, and until when.
    pub limited: Vec<(String, Timestamp)>,
    /// The machines by identity: this computer, or a machine of one space.
    /// Names are not identities across hubs.
    holders: Vec<String>,
    /// For a stand-in label, the machine it names, by the same identity:
    /// `codex@machine-1` of two hubs is two logins unless both are this
    /// computer.
    owner: Option<String>,
}

impl AppState {
    /// Every model login the paired spaces use, each once: spaces on hubs
    /// of one computer share its logins, so they would otherwise repeat.
    #[must_use]
    pub fn logins(&self, when: &When) -> Vec<Login> {
        let mut logins: Vec<Login> = Vec::new();
        let mut at_of: Vec<Option<Timestamp>> = Vec::new();
        for space in &self.spaces {
            let usage = space_usage(space);
            // A login shows once a machine is logged in to it, before it has
            // a reading or an account record.
            let probed = space
                .machines
                .iter()
                .filter(|machine| machine.status != MachineStatus::Revoked)
                .flat_map(|machine| {
                    BackendKind::ALL.iter().filter_map(|kind| {
                        let probe = serde_json::from_value::<Probe>(
                            machine.backends[kind.as_str()].clone(),
                        )
                        .ok()
                        .filter(Probe::usable)?;
                        Some((
                            *kind,
                            account_label(*kind, probe.account_label.as_deref(), machine.id),
                        ))
                    })
                })
                .collect::<Vec<_>>();
            let labels = usage
                .iter()
                .map(|usage| (usage.backend, usage.key.clone()))
                .chain(
                    space
                        .accounts
                        .iter()
                        .map(|account| (account.backend, account.label.clone())),
                )
                .chain(probed);
            for (backend, label) in labels {
                let mut machines = Vec::new();
                let mut holders = Vec::new();
                for (id, name) in account_machines(space, backend, &label) {
                    let local = space
                        .machines
                        .iter()
                        .any(|machine| machine.id == id && space.is_local_machine(machine));
                    if local {
                        machines.push("this computer".to_owned());
                        holders.push("this computer".to_owned());
                    } else {
                        machines.push(name);
                        holders.push(format!("{}/{id}", space.name));
                    }
                }
                // A label the CLI reported names one account wherever it is
                // used; a stand-in label names a machine of one hub, so it
                // is the same login only for the same machine.
                let owner = fallback_machine(backend, &label).map(|id| {
                    let local = space
                        .machines
                        .iter()
                        .any(|machine| machine.id == id && space.is_local_machine(machine));
                    if local {
                        "this computer".to_owned()
                    } else {
                        format!("{}/{id}", space.name)
                    }
                });
                let index = match logins.iter().position(|login| {
                    login.backend == backend && login.label == label && login.owner == owner
                }) {
                    Some(index) => {
                        let login = &mut logins[index];
                        for (machine, holder) in machines.into_iter().zip(holders) {
                            if !login.holders.contains(&holder) {
                                login.holders.push(holder);
                                login.machines.push(machine);
                            }
                        }
                        index
                    }
                    None => {
                        logins.push(Login {
                            backend,
                            provider: provider_name(backend),
                            label: label.clone(),
                            machines,
                            left: None,
                            read: None,
                            stale: false,
                            spaces: Vec::new(),
                            limited: Vec::new(),
                            holders,
                            owner,
                        });
                        at_of.push(None);
                        logins.len() - 1
                    }
                };
                let login = &mut logins[index];
                if !login.spaces.contains(&space.name) {
                    login.spaces.push(space.name.clone());
                }
                if let Some(reading) = usage
                    .iter()
                    .find(|usage| usage.backend == backend && usage.key == label)
                    && (login.left.is_none() || reading.reported_at > at_of[index])
                {
                    login.left = Some(reading.left_percent());
                    at_of[index] = reading.reported_at;
                }
                if let Some(until) = space
                    .accounts
                    .iter()
                    .find(|account| account.backend == backend && account.label == label)
                    .and_then(|account| account.cooldown_until)
                    .filter(|until| *until > when.now)
                    && !login.limited.iter().any(|(name, _)| *name == space.name)
                {
                    login.limited.push((space.name.clone(), until));
                }
            }
        }
        for (login, at) in logins.iter_mut().zip(at_of) {
            if login.left.is_some() {
                login.stale = usage_is_stale(at, when);
                let age = usage_age(at, when);
                login.read = Some(if login.stale {
                    format!("stale, {age}")
                } else {
                    age
                });
            }
        }
        logins
    }
}

/// One machine of one space.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MachineRow {
    /// Its name, and `Hub` when it hosts the space's hub.
    pub name: String,
    /// `online`, `offline · last seen 14:20`, `draining`, `revoked`.
    pub state: String,
    /// What each backend reported: `claude 2.1 logged in`, `codex not
    /// installed`.
    pub backends: Vec<String>,
    /// `gh logged in` or `gh not logged in`.
    pub gh: String,
    /// `1 of 2 running`, and `2 of 2 running · 1 lead replying` when a lead
    /// runs in the slot kept for leads.
    pub load: String,
}

/// Its tasks against its task limit, then any lead runs, which use the slot
/// kept for leads and so never fill it.
fn load_label(machine: &Machine) -> String {
    let tasks = format!(
        "{} of {} running",
        machine.running_tasks(),
        machine.max_parallel
    );
    match machine.leads {
        0 => tasks,
        1 => format!("{tasks} · 1 lead replying"),
        leads => format!("{tasks} · {leads} leads replying"),
    }
}

/// Whether `machine` is a worker that is still a member: one that new tasks
/// can be paused for.
#[must_use]
pub fn is_worker(machine: &Machine) -> bool {
    !machine.is_hub
        && machine.status != MachineStatus::Revoked
        && (machine.app_paired || machine.endpoint_id.starts_with("runner:"))
}

/// `Draining` while a paused worker finishes the run it has, then `Paused`.
#[must_use]
pub fn pause_label(pause: WorkerPause) -> &'static str {
    match pause {
        WorkerPause::Draining => "Draining",
        WorkerPause::Paused => "Paused",
    }
}

/// What a paused worker does with the tasks it has and the ones that wait.
#[must_use]
pub fn pause_hint(pause: WorkerPause) -> &'static str {
    match pause {
        WorkerPause::Draining => {
            "Finishing its current run. New tasks are paused in this space; tasks tied to this machine wait until you resume it."
        }
        WorkerPause::Paused => {
            "New tasks are paused in this space. Tasks tied to this machine wait until you resume it."
        }
    }
}

/// How the machines screen shows `machine`.
#[must_use]
pub fn machine_row(machine: &Machine, when: &When) -> MachineRow {
    let state = match (machine.status, machine.last_seen) {
        (MachineStatus::Offline, Some(seen)) => {
            format!("offline · last seen {}", when.moment(seen))
        }
        (status, _) => status.to_string(),
    };
    let backends = BackendKind::ALL
        .iter()
        .map(|kind| {
            let probe = machine
                .backends
                .get(kind.as_str())
                .and_then(|value| serde_json::from_value::<Probe>(value.clone()).ok());
            match probe {
                None => format!("{kind} not reported"),
                Some(probe) if !probe.installed => format!("{kind} not installed"),
                Some(probe) => {
                    let version = probe
                        .version
                        .map_or_else(String::new, |version| format!(" {version}"));
                    let login = if probe.logged_in {
                        "logged in"
                    } else {
                        "not logged in"
                    };
                    format!("{kind}{version} {login}")
                }
            }
        })
        .collect();
    MachineRow {
        name: if machine.is_hub {
            format!("{} · Hub", machine.name)
        } else {
            machine.name.clone()
        },
        state,
        backends,
        gh: if machine.gh_login {
            "gh logged in".to_owned()
        } else {
            "gh not logged in".to_owned()
        },
        load: load_label(machine),
    }
}

/// Why the scheduler will not give `machine` any task, and how to fix it:
/// an online machine whose report names no coding CLI that is both installed
/// and logged in. `None` when it has one, is not online, or has not reported
/// its tools yet.
#[must_use]
pub fn login_hint(machine: &Machine) -> Option<String> {
    if machine.status != MachineStatus::Online
        || machine
            .backends
            .as_object()
            .is_none_or(serde_json::Map::is_empty)
        || !usable_backends(&machine.backends).is_empty()
    {
        return None;
    }
    let restart = if machine.is_hub {
        "restart Threadlane"
    } else {
        "restart the worker"
    };
    let installed: Vec<&str> = BackendKind::ALL
        .iter()
        .filter(|kind| {
            machine
                .backends
                .get(kind.as_str())
                .and_then(|value| serde_json::from_value::<Probe>(value.clone()).ok())
                .is_some_and(|probe| probe.installed)
        })
        .map(|kind| kind.as_str())
        .collect();
    Some(if installed.is_empty() {
        format!(
            "No coding CLI installed, so no tasks run here. Install one on this machine, then {restart}."
        )
    } else {
        format!(
            "No coding CLI logged in, so no tasks run here. Log in to {} on this machine as the user that runs it, then {restart}.",
            installed.join(" or ")
        )
    })
}

impl AppState {
    /// Active tasks on local hub runners across paired spaces, regardless of the Inbox filter.
    #[must_use]
    pub fn local_running_tasks(&self) -> Option<usize> {
        let mut total = None;
        let mut sockets = HashSet::new();
        for space in &self.spaces {
            let Some(socket) = &space.local_socket else {
                continue;
            };
            if !socket.as_os_str().is_empty() && !sockets.insert(socket) {
                continue;
            }
            if space.reach != Reach::Reachable || space.gap(Part::Machines).is_some() {
                return None;
            }
            for machine in space.machines.iter().filter(|machine| machine.is_hub) {
                total = Some(total.unwrap_or(0) + space.machine_running_tasks(machine)?);
            }
        }
        total
    }

    /// This computer's hub in each space that reaches it over a local
    /// socket, in space order: one computer, however many spaces it serves.
    #[must_use]
    pub fn local_hub(&self) -> Vec<(&Space, &Machine)> {
        self.spaces
            .iter()
            .flat_map(|space| {
                space
                    .machines
                    .iter()
                    .filter(|machine| space.is_local_machine(machine))
                    .map(move |machine| (space, machine))
            })
            .collect()
    }

    /// Applies a pause or resume confirmed by the hub while the rest of the
    /// snapshot refreshes.
    pub fn worker_pause_changed(&mut self, space: &str, id: MachineId, pause: Option<WorkerPause>) {
        if let Some(machine) = self
            .spaces
            .iter_mut()
            .find(|known| known.name == space)
            .and_then(|space| space.machines.iter_mut().find(|machine| machine.id == id))
        {
            machine.pause = pause;
        }
    }

    /// Applies a limit confirmed by the hub while the rest of the snapshot refreshes.
    pub fn machine_slots_changed(&mut self, space: &str, id: MachineId, slots: u32) {
        if let Some(machine) = self
            .spaces
            .iter_mut()
            .find(|known| known.name == space)
            .and_then(|space| space.machines.iter_mut().find(|machine| machine.id == id))
        {
            machine.max_parallel = slots;
        }
    }

    /// The plan usage the space's machines report, one entry per account,
    /// in backend order, each with its newest reading and who reported it.
    #[must_use]
    pub fn provider_usage(&self, space: &str) -> Vec<ProviderUsage> {
        self.space(space).map(space_usage).unwrap_or_default()
    }

    /// What `machine` of `space` last reported of each account's usage. A
    /// shared account shows the account's newest number and who shares it,
    /// since no machine's share of it is known.
    #[must_use]
    pub fn machine_usage(&self, space: &str, id: MachineId, when: &When) -> Vec<MachineUsage> {
        let Some(space) = self.space(space) else {
            return Vec::new();
        };
        let Some(machine) = space.machines.iter().find(|machine| machine.id == id) else {
            return Vec::new();
        };
        space_usage(space)
            .into_iter()
            .filter(|account| account.machines.iter().any(|(id, _)| *id == machine.id))
            .map(|account| {
                let name = provider_name(account.backend);
                let own = account
                    .sources
                    .iter()
                    .find(|source| source.machine_id == machine.id);
                let (left, at) = if account.is_shared() {
                    (account.left_percent(), account.reported_at)
                } else {
                    own.map_or((account.left_percent(), account.reported_at), |own| {
                        (own.left, own.reported_at)
                    })
                };
                let stale = usage_is_stale(at, when);
                let age = usage_age(at, when);
                let age = if machine.status == MachineStatus::Offline {
                    format!("last reported {age}")
                } else if stale {
                    format!("stale, {age}")
                } else {
                    age
                };
                let label = if account.is_shared() {
                    let others: Vec<_> = account
                        .machines
                        .iter()
                        .filter(|(other, _)| *other != machine.id)
                        .map(|(_, name)| name.as_str())
                        .collect();
                    let on = account
                        .account
                        .as_deref()
                        .map_or_else(|| "one account".to_owned(), str::to_owned);
                    format!(
                        "{name} {left}% left on {on}, shared with {} · {age}",
                        others.join(", ")
                    )
                } else {
                    format!("{name} {left}% left · {age}")
                };
                MachineUsage {
                    backend: account.backend,
                    label,
                    left,
                    stale,
                }
            })
            .collect()
    }

    /// The Machines row of the sidebar: `2 of 3 online` in the selected
    /// space, and the tasks running on this computer when known, labelled
    /// as tasks. `None` while the count is unknown.
    #[must_use]
    pub fn machines_footer(&self) -> Option<String> {
        let space = self.selected_space()?;
        if space.reach != Reach::Reachable || space.gap(Part::Machines).is_some() {
            return None;
        }
        let total = space.machine_total();
        if total == 0 {
            return None;
        }
        let mut line = format!("{} of {total} online", space.online());
        if let Some(running) = self.local_running_tasks().filter(|running| *running > 0) {
            line.push_str(&format!(
                " · {running} {} running",
                count_form(running, "task", "tasks")
            ));
        }
        Some(line)
    }

    /// Which online machines in this space report a usable backend for the agent.
    #[must_use]
    pub fn agent_runs_on(&self, space: &str, agent: &Agent) -> Option<String> {
        let space = self.space(space)?;
        if space.gap(Part::Machines).is_some() {
            return None;
        }
        let names: Vec<_> = space
            .machines
            .iter()
            .filter(|machine| machine.status == MachineStatus::Online)
            .filter(|machine| {
                usable_backends(&machine.backends)
                    .iter()
                    .any(|kind| agent.backends.is_empty() || agent.backends.contains(kind))
            })
            .map(|machine| machine.name.as_str())
            .collect();
        Some(if names.is_empty() {
            "No online machine has a usable backend.".to_owned()
        } else {
            format!("Runs on {}", names.join(", "))
        })
    }
}

/// A run that can be opened from its machine.
#[derive(Debug, Clone)]
pub struct MachineRun {
    /// Where the run's work can be opened.
    pub destination: Destination,
    /// Work title and timing.
    pub label: String,
    /// Whether the run still holds a slot.
    pub active: bool,
    id: RunId,
    at: Timestamp,
    machine: MachineId,
}

impl MachineRun {
    /// The run's stable identifier.
    #[must_use]
    pub fn id(&self) -> RunId {
        self.id
    }
}

/// The selected machine's observed data.
#[derive(Debug)]
pub struct MachineDetail {
    pub slots: u32,
    pub runner_slots: u32,
    pub running_tasks: Option<usize>,
    pub local: bool,
    pub limit_writable: bool,
    /// The current report.
    pub report: MachineRow,
    /// The reported membership state.
    pub status: MachineStatus,
    /// How far the owner's pause of new tasks has got, if it is paused.
    pub pause: Option<WorkerPause>,
    /// OS and architecture, where reported.
    pub platform: Option<String>,
    /// When the hub heard from this machine.
    pub last_seen: Option<String>,
    /// Percent of available run slots held, if reported.
    pub occupancy: Option<f32>,
    /// Whether the machine has reported its tools.
    pub tools_reported: bool,
    /// Space accounts for the backends installed on this machine.
    pub accounts: Vec<String>,
}

/// Runs the selected space's existing overview endpoints reported.
#[derive(Debug)]
pub struct MachineHistory {
    space: String,
    runs: Result<Vec<MachineRun>, ClientError>,
}

/// Loads task and lead run records using the space's overview endpoints.
pub async fn load_machine_history(core: &ClientCore, space: &str, when: &When) -> MachineHistory {
    async fn load(
        core: &ClientCore,
        space: &str,
        when: &When,
    ) -> Result<Vec<MachineRun>, ClientError> {
        let in_space = Some(space);
        let mut runs = Vec::new();
        let mut seen = HashSet::new();
        let display = |run: Run, destination: Destination, title: &str| {
            let at = run.ended_at.unwrap_or(run.started_at);
            MachineRun {
                destination,
                label: format!("{title} · {} · {}", run.status, when.moment(at)),
                active: run.status == RunStatus::Active,
                id: run.id,
                at,
                machine: run.machine_id,
            }
        };
        // shortcut: overview can only list runs by lane; fetch once per task
        // until overview can return a machine-scoped history.
        let mut listed_tasks = HashSet::new();
        for project in core.project_list(in_space, true).await?.projects {
            let named = Some(project.name.as_str());
            for row in core.lead_runs(in_space, named).await? {
                if !seen.insert(row.run.id) {
                    continue;
                }
                runs.push(display(
                    row.run,
                    Destination::Lead(space.to_owned(), project.name.clone()),
                    &format!("{} · lead", project.name),
                ));
            }
            for task in core.tasks(in_space, named).await? {
                let id = task.task.id;
                if !listed_tasks.insert(id) {
                    continue;
                }
                let title = format!("{id} {}", task.task.title);
                for row in core.task(in_space, &id.to_string()).await?.runs {
                    if !seen.insert(row.run.id) {
                        continue;
                    }
                    runs.push(display(
                        row.run,
                        Destination::Task(space.to_owned(), id),
                        &title,
                    ));
                }
            }
        }
        runs.sort_by_key(|row| std::cmp::Reverse((row.at, row.id)));
        Ok(runs)
    }
    MachineHistory {
        space: space.to_owned(),
        runs: load(core, space, when).await,
    }
}

impl AppState {
    /// Takes the history returned by the selected space.
    pub fn apply_machine_history(&mut self, history: MachineHistory) {
        self.machine_history.insert(
            history.space,
            history.runs.map_err(|error| describe(&error)),
        );
    }

    /// The current and recent runs of one machine.
    pub fn machine_runs(
        &self,
        space: &str,
        machine: MachineId,
    ) -> Result<(Vec<&MachineRun>, Vec<&MachineRun>), Gap> {
        let runs = self
            .machine_history
            .get(space)
            .ok_or(Gap::Loading)?
            .as_ref()
            .map_err(|why| Gap::Failed(why.clone()))?;
        let (active, mut recent): (Vec<_>, Vec<_>) = runs
            .iter()
            .filter(|row| row.machine == machine)
            .partition(|row| row.active);
        recent.truncate(10);
        Ok((active, recent))
    }

    /// Formats only the observations available in the hub's machine report.
    #[must_use]
    pub fn machine_detail(&self, space: &str, id: MachineId, when: &When) -> Option<MachineDetail> {
        let space = self.space(space)?;
        let machine = space.machines.iter().find(|machine| machine.id == id)?;
        let platform: Vec<_> = ["os", "arch"]
            .into_iter()
            .filter_map(|field| machine.capabilities[field].as_str())
            .collect();
        let account_matches = |account: &&threadlane_core::model::Account| {
            let reported = &machine.backends[account.backend.as_str()];
            reported["installed"].as_bool() == Some(true)
                && account.label
                    == account_label(
                        account.backend,
                        reported["account_label"].as_str(),
                        machine.id,
                    )
        };
        Some(MachineDetail {
            slots: machine.max_parallel,
            runner_slots: machine.capabilities["max_parallel"]
                .as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .unwrap_or(machine.max_parallel),
            running_tasks: space.machine_running_tasks(machine),
            local: space.is_local_machine(machine),
            limit_writable: space.limit_writable(machine),
            report: machine_row(machine, when),
            status: machine.status,
            pause: machine
                .pause
                .filter(|_| machine.status != MachineStatus::Revoked),
            platform: (!platform.is_empty()).then(|| platform.join(" · ")),
            tools_reported: machine.last_seen.is_some(),
            last_seen: machine.last_seen.map(|seen| when.moment(seen)),
            occupancy: (space.reach == Reach::Reachable
                && matches!(
                    machine.status,
                    MachineStatus::Online | MachineStatus::Draining
                )
                && machine.last_seen.is_some()
                && machine.max_parallel != 0)
                .then(|| {
                    100. * machine.running_tasks().min(machine.max_parallel) as f32
                        / machine.max_parallel as f32
                }),
            accounts: space
                .accounts
                .iter()
                .filter(account_matches)
                .map(|account| {
                    let base = format!("{} · {}", account.label, account.backend);
                    account.cooldown_until.map_or(base.clone(), |until| {
                        format!("{base} · cooldown until {}", when.moment(until))
                    })
                })
                .collect(),
        })
    }
}
