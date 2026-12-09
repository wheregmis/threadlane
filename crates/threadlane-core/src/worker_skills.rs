//! Which workers can resolve an agent's bound skills (#882).
//!
//! A runner reports, with its machine report, the personal skill names each
//! usable backend lists on it: provider and name only, never a path or a
//! file's contents. The agent editor shows from it, per eligible worker and
//! binding, whether the skill is available, missing or unknown. It is a
//! preview: the runner's resolver at launch stays the source of truth, and
//! it still skips a name the run's repository also defines.

use serde::{Deserialize, Serialize};
use serde_json::Value as Json;

use crate::ids::MachineId;
use crate::model::{BackendKind, SkillBinding};
use crate::time::Timestamp;

/// The field of a [`MachineReport`](crate::model::MachineReport)'s
/// `capabilities` that carries the inventory. Older runners leave it out.
pub const CAPABILITY: &str = "skills";

/// The most names one backend reports. A backend with more reports none, so
/// a name cut off is shown as unknown rather than missing.
pub const MAX_NAMES: usize = 256;

/// A report older than this is stale: shown as unknown, not as missing.
pub const STALE_AFTER: std::time::Duration = std::time::Duration::from_secs(15 * 60);

/// Encodes what each backend listed as the `skills` capability: backend name
/// to its sorted, valid names. A backend over [`MAX_NAMES`] is left out.
#[must_use]
pub fn encode(listed: &[(BackendKind, Vec<String>)]) -> Json {
    let map = listed
        .iter()
        .filter_map(|(kind, names)| {
            let mut names: Vec<&str> = names
                .iter()
                .map(String::as_str)
                .filter(|name| SkillBinding::valid_name(name))
                .collect();
            names.sort();
            names.dedup();
            (names.len() <= MAX_NAMES).then(|| (kind.as_str().to_owned(), Json::from(names)))
        })
        .collect();
    Json::Object(map)
}

/// The names `kind` reported in a machine's `capabilities`, or `None` when
/// the machine reported none for it: an older runner, a backend that is not
/// usable there, or one whose listing failed or was too long.
#[must_use]
pub fn reported(capabilities: &Json, kind: BackendKind) -> Option<Vec<String>> {
    let names = capabilities
        .get(CAPABILITY)?
        .get(kind.as_str())?
        .as_array()?;
    let names: Vec<String> = names
        .iter()
        .filter_map(Json::as_str)
        .filter(|name| SkillBinding::valid_name(name))
        .map(str::to_owned)
        .take(MAX_NAMES)
        .collect();
    Some(names)
}

/// Whether a worker's inventory can be trusted now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportState {
    /// Online with a report newer than [`STALE_AFTER`].
    Fresh,
    /// Offline: its last report may no longer hold.
    Offline,
    /// Online, but its last report is older than [`STALE_AFTER`].
    Stale,
    /// It sent no inventory, as a runner from before #882 does.
    NotReported,
}

/// One backend's names on a worker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderSkills {
    pub backend: BackendKind,
    pub names: Vec<String>,
}

/// A worker eligible for new tasks of a project, and what it reported.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerSkills {
    pub machine: MachineId,
    pub name: String,
    pub is_hub: bool,
    pub state: ReportState,
    pub last_seen: Option<Timestamp>,
    /// Only the backends it listed. Empty unless the state is fresh.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub providers: Vec<ProviderSkills>,
}

/// Whether a worker can resolve one binding, as its last report says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "reason", rename_all = "snake_case")]
pub enum Availability {
    Available,
    /// The backend listed its skills and this name is not among them.
    Missing,
    Unknown(UnknownReason),
}

/// Why a worker's availability is unknown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnknownReason {
    Offline,
    Stale,
    /// An older runner that sends no inventory.
    NotReported,
    /// The backend is not usable there, or could not list its skills.
    NotListed,
}

impl WorkerSkills {
    /// Builds the entry for `machine` as of `now`. `online` is whether the
    /// hub counts it online; `capabilities` is its last report.
    #[must_use]
    pub fn from_report(
        machine: MachineId,
        name: String,
        is_hub: bool,
        online: bool,
        last_seen: Option<Timestamp>,
        capabilities: &Json,
        now: Timestamp,
    ) -> Self {
        let has_inventory = capabilities.get(CAPABILITY).is_some_and(Json::is_object);
        let state = if !online || last_seen.is_none() {
            ReportState::Offline
        } else if !has_inventory {
            ReportState::NotReported
        } else if last_seen.is_some_and(|seen| now.saturating_since(seen) > STALE_AFTER) {
            ReportState::Stale
        } else {
            ReportState::Fresh
        };
        let providers = if state == ReportState::Fresh {
            BackendKind::ALL
                .iter()
                .filter_map(|kind| {
                    reported(capabilities, *kind).map(|names| ProviderSkills {
                        backend: *kind,
                        names,
                    })
                })
                .collect()
        } else {
            Vec::new()
        };
        Self {
            machine,
            name,
            is_hub,
            state,
            last_seen,
            providers,
        }
    }

    /// Whether this worker can resolve `binding`. Only the binding's own
    /// provider is checked: a run never swaps a skill to another provider.
    #[must_use]
    pub fn availability(&self, binding: &SkillBinding) -> Availability {
        match self.state {
            ReportState::Offline => return Availability::Unknown(UnknownReason::Offline),
            ReportState::Stale => return Availability::Unknown(UnknownReason::Stale),
            ReportState::NotReported => return Availability::Unknown(UnknownReason::NotReported),
            ReportState::Fresh => {}
        }
        match self.providers.iter().find(|p| p.backend == binding.backend) {
            None => Availability::Unknown(UnknownReason::NotListed),
            Some(listed) if listed.names.contains(&binding.name) => Availability::Available,
            Some(_) => Availability::Missing,
        }
    }
}

impl Availability {
    /// The word the agent editor shows.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Available => "Available",
            Self::Missing => "Missing",
            Self::Unknown(_) => "Unknown",
        }
    }

    /// Why, for the editor's tooltip.
    #[must_use]
    pub const fn detail(self) -> &'static str {
        match self {
            Self::Available => {
                "Installed as a personal skill. A run still skips it if its repository defines the same name."
            }
            Self::Missing => {
                "Its provider listed its skills on this worker and this one is not among them."
            }
            Self::Unknown(UnknownReason::Offline) => "The worker is offline.",
            Self::Unknown(UnknownReason::Stale) => "The worker's last report is out of date.",
            Self::Unknown(UnknownReason::NotReported) => {
                "The worker runs an older version that does not report its skills."
            }
            Self::Unknown(UnknownReason::NotListed) => {
                "The provider is not set up on this worker, or could not list its skills."
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn binding(backend: BackendKind, name: &str) -> SkillBinding {
        SkillBinding {
            backend,
            name: name.to_owned(),
        }
    }

    fn worker(online: bool, seen: i64, capabilities: &Json, now: i64) -> WorkerSkills {
        WorkerSkills::from_report(
            MachineId::from(1),
            "w".into(),
            false,
            online,
            Some(Timestamp::from_millis(seen)),
            capabilities,
            Timestamp::from_millis(now),
        )
    }

    #[test]
    fn encode_sorts_drops_invalid_and_skips_an_overlong_backend() {
        let many: Vec<String> = (0..=MAX_NAMES).map(|i| format!("s{i}")).collect();
        let encoded = encode(&[
            (
                BackendKind::Claude,
                vec!["b".into(), "a".into(), "a".into(), "../x".into()],
            ),
            (BackendKind::Codex, many),
        ]);
        assert_eq!(encoded, json!({"claude": ["a", "b"]}));
    }

    #[test]
    fn availability_is_per_provider_and_unknown_unless_fresh() {
        let caps = json!({"skills": {"claude": ["review"], "codex": []}});
        let fresh = worker(true, 1_000, &caps, 2_000);
        assert_eq!(
            fresh.availability(&binding(BackendKind::Claude, "review")),
            Availability::Available
        );
        // Same name under another provider is not taken as a match.
        assert_eq!(
            fresh.availability(&binding(BackendKind::Codex, "review")),
            Availability::Missing
        );
        assert_eq!(
            fresh.availability(&binding(BackendKind::Antigravity, "review")),
            Availability::Unknown(UnknownReason::NotListed)
        );
        let offline = worker(false, 1_000, &caps, 2_000);
        assert_eq!(offline.state, ReportState::Offline);
        assert!(offline.providers.is_empty());
        assert_eq!(
            offline.availability(&binding(BackendKind::Claude, "review")),
            Availability::Unknown(UnknownReason::Offline)
        );
        let older = worker(true, 1_000, &json!({"os": "linux"}), 2_000);
        assert_eq!(
            older.availability(&binding(BackendKind::Claude, "review")),
            Availability::Unknown(UnknownReason::NotReported)
        );
        let late = i64::try_from(STALE_AFTER.as_millis()).unwrap() + 1_001;
        let stale = worker(true, 0, &caps, late);
        assert_eq!(
            stale.availability(&binding(BackendKind::Claude, "review")),
            Availability::Unknown(UnknownReason::Stale)
        );
    }
}
