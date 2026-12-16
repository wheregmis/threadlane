//! Importing the skills of an Agent Plugins 1.0 bundle from GitHub (#884).
//!
//! The hub reads a bundle at one commit and keeps what it read. The owner
//! reviews a [`BundlePreview`] of it, then installs that review on one
//! worker: the hub sends the kept [`SkillBundle`], never a fresh download,
//! to that worker alone. The worker checks it again and writes it under its
//! own data directory, which belongs to one space, so the provider homes
//! that other spaces and the user's own sessions share stay as they were.
//! Nothing in a bundle is run by importing it.

use std::collections::BTreeSet;
use std::fmt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value as Json;

use crate::ids::MachineId;
use crate::model::BackendKind;

/// The field of a [`MachineReport`](crate::model::MachineReport)'s
/// `capabilities` a runner sets to `true` when it can import skills.
pub const CAPABILITY: &str = "skill_import";

/// The field of a [`MachineReport`](crate::model::MachineReport)'s
/// `capabilities` a runner sets to `true` when it can update and remove the
/// skills it imported (#907).
pub const CHANGE_CAPABILITY: &str = "skill_change";

/// A worker that enforces a pinned rollout's displayed inventory at write time.
pub const ROLLOUT_CAPABILITY: &str = "skill_rollout_guard";

/// The field of a [`MachineReport`](crate::model::MachineReport)'s
/// `capabilities` that lists the bundles a runner imported, as
/// [`InstalledBundle`]s (#907).
pub const INSTALLED_CAPABILITY: &str = "imported_skills";

/// The file that makes a directory a skill.
pub const SKILL_FILE: &str = "SKILL.md";

/// The most files one import may hold.
pub const MAX_FILES: usize = 256;

/// The most bytes one import may hold, so it fits a worker message.
pub const MAX_BYTES: usize = 2 << 20;

/// Where a runner that keeps its imports under `base` puts the skill
/// directories: the root its backends look in.
#[must_use]
pub fn skills_root(base: &Path) -> PathBuf {
    base.join("skills")
}

/// The `SKILL.md` of the imported skill `name` under `root`, if it is there.
#[must_use]
pub fn imported_file(root: &Path, name: &str) -> Option<PathBuf> {
    let file = root.join(name).join(SKILL_FILE);
    (valid_skill_name(name) && file.is_file()).then_some(file)
}

/// An Agent Skills name: 1 to 64 lowercase letters, digits and single inner
/// hyphens.
#[must_use]
pub fn valid_skill_name(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && !name.starts_with('-')
        && !name.ends_with('-')
        && !name.contains("--")
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// An Agent Plugins name: 1 to 64 lowercase letters, digits, `-` and `.`,
/// alphanumeric at both ends, with no `--` or `..`.
#[must_use]
pub fn valid_bundle_name(name: &str) -> bool {
    let edge = |b: Option<u8>| b.is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit());
    name.len() <= 64
        && edge(name.bytes().next())
        && edge(name.bytes().last())
        && !name.contains("--")
        && !name.contains("..")
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'.'))
}

/// Whether `path` is a relative path that stays inside the directory it is
/// joined to on every platform, and cannot reach Git's own files.
#[must_use]
pub fn safe_path(path: &str) -> bool {
    path.len() <= 512
        && path.split('/').all(|part| {
            !part.is_empty()
                && part.len() <= 200
                && part != "."
                && part != ".."
                && !part.eq_ignore_ascii_case(".git")
                && !part.ends_with(['.', ' '])
                && !part
                    .chars()
                    .any(|c| c.is_control() || matches!(c, '\\' | ':'))
        })
}

/// One file of a skill.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillFile {
    /// Relative to the skill's directory, with `/` between parts.
    pub path: String,
    pub executable: bool,
    #[serde(with = "crate::attachment::base64_bytes")]
    pub data: std::sync::Arc<[u8]>,
}

impl fmt::Debug for SkillFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SkillFile")
            .field("path", &self.path)
            .field("bytes", &self.data.len())
            .finish()
    }
}

/// One skill of a bundle, installed as a directory called `name`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BundleSkill {
    pub name: String,
    pub files: Vec<SkillFile>,
}

/// Where a bundle was read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BundleSource {
    /// GitHub `owner/name`.
    pub repository: String,
    /// The bundle's directory in the repository; empty for its root.
    pub path: String,
    /// The full commit it was read at.
    pub commit: String,
    /// The branch or tag the link named, which an update reads again
    /// (#907). `None` for the default branch, and for imports from before
    /// #907.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
}

impl BundleSource {
    /// GitHub repository names are case-insensitive, folder paths are not.
    #[must_use]
    pub fn same_folder(&self, other: &Self) -> bool {
        self.repository.eq_ignore_ascii_case(&other.repository) && self.path == other.path
    }

    /// The bundle's page at the commit it was read at.
    #[must_use]
    pub fn url(&self) -> String {
        let url = format!(
            "https://github.com/{}/tree/{}",
            self.repository, self.commit
        );
        if self.path.is_empty() {
            url
        } else {
            format!("{url}/{}", self.path.replace(' ', "%20"))
        }
    }
}

/// The reviewed content a worker installs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillBundle {
    pub name: String,
    pub source: BundleSource,
    /// What the manifest, or else the repository, names as the license.
    pub license: Option<String>,
    /// The license file kept beside the skills.
    pub license_text: Option<String>,
    pub skills: Vec<BundleSkill>,
}

impl SkillBundle {
    /// Checks names, paths and limits. The hub checks before it offers a
    /// review, and the worker again before it writes.
    ///
    /// # Errors
    ///
    /// Says what makes the bundle unsafe to write.
    pub fn check(&self) -> Result<(), String> {
        if !valid_bundle_name(&self.name) {
            return Err(format!("{:?} is not a valid bundle name", self.name));
        }
        if self.source.commit.len() < 40
            || !self.source.commit.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err("the bundle names no full commit".to_owned());
        }
        if self.skills.is_empty() {
            return Err("the bundle has no skill to import".to_owned());
        }
        let mut names = BTreeSet::new();
        let (mut files, mut bytes) = (0, 0);
        for skill in &self.skills {
            if !valid_skill_name(&skill.name) || !names.insert(&skill.name) {
                return Err(format!("{:?} is not a valid skill name", skill.name));
            }
            // Case-insensitive file systems would merge two such files.
            let mut paths = BTreeSet::new();
            for file in &skill.files {
                if !safe_path(&file.path) || !paths.insert(file.path.to_lowercase()) {
                    return Err(format!(
                        "unsafe path {:?} in the skill {}",
                        file.path, skill.name
                    ));
                }
                files += 1;
                bytes += file.data.len();
            }
            if !skill.files.iter().any(|file| file.path == SKILL_FILE) {
                return Err(format!("the skill {} has no {SKILL_FILE}", skill.name));
            }
        }
        if files > MAX_FILES || bytes > MAX_BYTES {
            return Err(too_large());
        }
        Ok(())
    }
}

/// Why a bundle over [`MAX_FILES`] or [`MAX_BYTES`] is refused.
#[must_use]
pub fn too_large() -> String {
    format!(
        "the bundle's skills are over the limit of {MAX_FILES} files and {} MiB",
        MAX_BYTES >> 20
    )
}

/// A file as the review lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreviewFile {
    pub path: String,
    pub bytes: u64,
    pub executable: bool,
}

/// A skill as the review lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreviewSkill {
    pub name: String,
    pub description: String,
    pub files: Vec<PreviewFile>,
}

/// Something in the bundle an import leaves out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeftOut {
    /// A path or manifest field in the bundle.
    pub item: String,
    /// What it is, or why it is left out.
    pub reason: String,
}

/// Whether a worker can take an import now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImportState {
    Ready,
    Offline,
    /// It runs a version from before #884.
    Outdated,
}

/// A worker of the space, as a place to install.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportWorker {
    pub machine: MachineId,
    pub name: String,
    pub is_hub: bool,
    pub state: ImportState,
}

impl ImportState {
    /// Reads it from whether the worker is online and what it last reported.
    #[must_use]
    pub fn of(online: bool, capabilities: &Json) -> Self {
        Self::with(online, capabilities, CAPABILITY)
    }

    /// Whether the worker can update or remove its imports now (#907).
    #[must_use]
    pub fn of_change(online: bool, capabilities: &Json) -> Self {
        Self::with(online, capabilities, CHANGE_CAPABILITY)
    }

    fn with(online: bool, capabilities: &Json, capability: &str) -> Self {
        if !online {
            Self::Offline
        } else if capabilities.get(capability) == Some(&Json::Bool(true)) {
            Self::Ready
        } else {
            Self::Outdated
        }
    }
}

/// What the owner reviews before installing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BundlePreview {
    /// Names exactly this content: the SHA-256 of the kept [`SkillBundle`].
    /// Installing takes it, so nothing newer can be installed instead.
    pub review: String,
    pub source: BundleSource,
    pub name: String,
    pub version: Option<String>,
    pub description: Option<String>,
    pub author: Option<String>,
    /// The license the bundle's manifest names.
    pub license: Option<String>,
    /// The license GitHub found in the repository at this commit.
    pub repository_license: Option<String>,
    pub skills: Vec<PreviewSkill>,
    /// MCP servers, hooks, provider extensions and skills that cannot be
    /// imported. None of it is installed or turned on.
    pub left_out: Vec<LeftOut>,
    pub workers: Vec<ImportWorker>,
}

/// What became of one skill on the worker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SkillResult {
    Installed,
    /// The same files were already imported.
    Unchanged,
    /// Something else has that name, and it was left as it is.
    Kept {
        reason: String,
    },
    /// An update replaced its files with the reviewed revision's (#907).
    Updated,
    /// An update or a removal deleted it from the worker (#907).
    Removed,
}

/// One skill's result, and which backends list it afterwards.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillOutcome {
    pub name: String,
    pub result: SkillResult,
    /// The backends whose own skill listing on the worker now has it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub found_by: Vec<BackendKind>,
    /// Whether each usable provider on the worker can load it (#906), apart
    /// from whether its files are in place. Empty from an older worker, or
    /// one with no usable provider: readiness is then unknown.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub readiness: Vec<ProviderReadiness>,
}

/// Whether one provider on a worker can load an imported skill (#906).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderReadiness {
    pub backend: BackendKind,
    pub state: SkillReadiness,
}

/// What a provider's own skill listing showed for an imported skill.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum SkillReadiness {
    /// Its listing has the skill, so a run can use it.
    Ready,
    /// It cannot load the skill, for this reason (for example, it does not
    /// read skills Threadlane imports, or its CLI refused their folder).
    Unsupported { reason: String },
    /// Its listing failed, so whether it can load the skill is unknown.
    DiscoveryFailed { reason: String },
    /// Its listing worked but left the skill out, and it gave no reason.
    NotListed,
}

/// What a worker reports: each skill's outcome, or why it wrote nothing more.
pub type ImportOutcome = Result<Vec<SkillOutcome>, String>;

/// A bundle Threadlane imported on a worker, and the skills it put there
/// (#907). One bundle imported at two commits is two of these.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstalledBundle {
    pub name: String,
    pub source: BundleSource,
    /// The skill directories this import wrote, sorted. Skills it left as
    /// they were belong to whatever wrote them.
    pub skills: Vec<String>,
}

impl InstalledBundle {
    /// Whether this is the import of `name` at `commit`.
    #[must_use]
    pub fn is(&self, name: &str, commit: &str) -> bool {
        self.name == name && self.source.commit == commit
    }
}

/// The imports a machine's `capabilities` list, or `None` when it lists
/// none: a runner from before #907, or one that takes no imports.
#[must_use]
pub fn installed(capabilities: &Json) -> Option<Vec<InstalledBundle>> {
    serde_json::from_value(capabilities.get(INSTALLED_CAPABILITY)?.clone()).ok()
}

/// A worker of the space and what Threadlane imported there (#907).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerImports {
    pub machine: MachineId,
    pub name: String,
    pub is_hub: bool,
    /// Whether it can update or remove them now. An offline worker shows
    /// what it last reported.
    pub state: ImportState,
    pub bundles: Vec<InstalledBundle>,
}

/// An agent of the space and the skill names it binds (#907). Bindings are
/// by name, so an agent bound to a skill uses it on every worker that has
/// it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoundAgent {
    pub agent: crate::ids::AgentId,
    pub name: String,
    pub skills: Vec<String>,
}

/// The agents among `bound` that bind any of `skills`, each with the names
/// it binds of them.
#[must_use]
pub fn bound_to<'a>(bound: &'a [BoundAgent], skills: &[String]) -> Vec<(&'a str, Vec<&'a str>)> {
    bound
        .iter()
        .filter_map(|agent| {
            let names: Vec<&str> = agent
                .skills
                .iter()
                .filter(|name| skills.contains(name))
                .map(String::as_str)
                .collect();
            (!names.is_empty()).then_some((agent.name.as_str(), names))
        })
        .collect()
}

/// What Threadlane imported on each worker of the space, and which agents
/// bind which skill names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportedSkills {
    pub workers: Vec<WorkerImports>,
    pub bound: Vec<BoundAgent>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rollouts: Vec<SkillRollout>,
}

/// The exact reviewed bundle revision selected for a space.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillPin {
    pub review: String,
    pub name: String,
    pub source: BundleSource,
    pub skills: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillRollout {
    pub pin: SkillPin,
    pub workers: Vec<RolloutWorker>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RolloutWorker {
    pub machine: MachineId,
    pub name: String,
    pub state: RolloutState,
    /// Exact import that the owner sees when choosing a worker sync.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected: Option<InstalledBundle>,
    /// Providers that last listed all the required names on a current worker.
    pub listed_by: Vec<BackendKind>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum RolloutState {
    Current,
    Missing,
    Behind { commit: String },
    Incomplete,
    Conflicting,
    Offline,
    Outdated,
    Unknown,
}

/// Finds the sole source-folder import that a pin may sync.
///
/// # Errors
/// A different import owns a target name, or the source has multiple revisions.
pub fn rollout_entry<'a>(
    name: &str,
    source: &BundleSource,
    names: &[String],
    installed: &'a [InstalledBundle],
) -> Result<Option<&'a InstalledBundle>, String> {
    let mut matching = None;
    for entry in installed {
        if entry.source.same_folder(source) {
            if matching.replace(entry).is_some()
                || (entry.source.commit == source.commit && entry.name != name)
            {
                return Err("ambiguous or conflicting imports".to_owned());
            }
        } else if entry.is(name, &source.commit)
            || entry.skills.iter().any(|skill| names.contains(skill))
        {
            return Err("ambiguous or conflicting imports".to_owned());
        }
    }
    if let Some(old) = matching
        && installed.iter().any(|other| {
            !old.source.same_folder(&other.source)
                && other.skills.iter().any(|skill| old.skills.contains(skill))
        })
    {
        return Err("ambiguous or conflicting imports".to_owned());
    }
    Ok(matching)
}

/// What the owner reviews before updating an import (#907): the revision
/// installed now and the one the update would install in its place.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillUpdate {
    pub machine: MachineId,
    pub worker: String,
    pub installed: InstalledBundle,
    /// The newer revision. Its `review` is what an update installs.
    pub preview: BundlePreview,
    pub bound: Vec<BoundAgent>,
}

impl SkillUpdate {
    /// Whether the reviewed revision is the one installed.
    #[must_use]
    pub fn is_current(&self) -> bool {
        self.installed.source.commit == self.preview.source.commit
    }

    /// The installed skills the newer revision no longer has, which an
    /// update removes.
    #[must_use]
    pub fn dropped(&self) -> Vec<String> {
        self.installed
            .skills
            .iter()
            .filter(|name| !self.preview.skills.iter().any(|skill| &skill.name == *name))
            .cloned()
            .collect()
    }
}

/// A change to what a worker imported (#907). The worker refuses it whole
/// unless `name` at `commit` is still installed there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SkillChange {
    /// Replace the skills of that import with the reviewed `bundle`, read
    /// from the same repository folder.
    Update {
        name: String,
        commit: String,
        bundle: Box<SkillBundle>,
    },
    /// Delete the skills of that import.
    Remove { name: String, commit: String },
    /// Install or replace only the exact source inventory shown to the owner.
    SyncPinned {
        expected: Option<InstalledBundle>,
        bundle: Box<SkillBundle>,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bundle(paths: &[&str]) -> SkillBundle {
        SkillBundle {
            name: "testing-automation".into(),
            source: BundleSource {
                repository: "acme/plugins".into(),
                path: "plugins/testing automation".into(),
                commit: "a".repeat(40),
                reference: None,
            },
            license: None,
            license_text: None,
            skills: vec![BundleSkill {
                name: "junit".into(),
                files: paths
                    .iter()
                    .map(|path| SkillFile {
                        path: (*path).into(),
                        executable: false,
                        data: b"x".as_slice().into(),
                    })
                    .collect(),
            }],
        }
    }

    #[test]
    fn unsafe_or_colliding_paths_are_refused() {
        assert_eq!(bundle(&["SKILL.md", "references/a b.md"]).check(), Ok(()));
        for path in [
            "../evil",
            "a/../../evil",
            "/etc/passwd",
            "a//b",
            "./a",
            "",
            "a\\..\\b",
            "C:evil",
            ".git/hooks/pre-commit",
            "x/.GIT/config",
            "a\nb",
            "dot.",
            "skill.md",
        ] {
            assert!(bundle(&["SKILL.md", path]).check().is_err(), "{path:?}");
        }
        assert!(bundle(&["README.md"]).check().is_err(), "no SKILL.md");
    }

    #[test]
    fn names_and_limits_are_checked() {
        for name in ["../x", "Upper", "-a", "a-", "a--b", "", "a:b"] {
            let mut bad = bundle(&["SKILL.md"]);
            bad.skills[0].name = name.into();
            assert!(bad.check().is_err(), "{name:?}");
        }
        for (name, valid) in [
            ("my-plugin", true),
            ("acme.tools", true),
            ("a", true),
            ("My-Plugin", false),
            ("-start", false),
            ("has--double", false),
            ("too.many..dots", false),
        ] {
            assert_eq!(valid_bundle_name(name), valid, "{name}");
        }
        let mut moving = bundle(&["SKILL.md"]);
        moving.source.commit = "main".into();
        assert!(moving.check().is_err(), "a branch is not a commit");
        let mut large = bundle(&["SKILL.md"]);
        large.skills[0].files[0].data = vec![0; MAX_BYTES + 1].into();
        assert_eq!(large.check(), Err(too_large()));
    }

    #[test]
    fn a_bundle_survives_the_wire_byte_for_byte() {
        let mut sent = bundle(&["SKILL.md"]);
        sent.skills[0].files[0].data = vec![0, 159, 146, 150, 255].into();
        let wire = serde_json::to_string(&sent).unwrap();
        assert_eq!(serde_json::from_str::<SkillBundle>(&wire).unwrap(), sent);
        assert!(sent.source.url().ends_with("/plugins/testing%20automation"));
    }
}
