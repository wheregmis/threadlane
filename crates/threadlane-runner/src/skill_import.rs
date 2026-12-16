//! Writing reviewed skills into the space's own directory (#884), and
//! updating or removing them again (#907).
//!
//! `<base>/skills/<name>` holds each skill, `<base>/bundles` a record of
//! where it came from, and `<base>/installed.json` which import wrote which
//! skill. Files are only written, never run. An import replaces nothing
//! that exists: a skill is written to a staging directory and then moved to
//! a name that is free. An update or a removal touches only the skills its
//! import wrote, and puts every one of them back if any step fails.

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::time::Duration;

use threadlane_core::model::BackendKind;
use threadlane_core::skill_import::{
    BundleSkill, ImportOutcome, InstalledBundle, SkillBundle, SkillOutcome, SkillResult,
    rollout_entry, skills_root,
};

/// Which import wrote which skill.
const INVENTORY: &str = "installed.json";
/// How long before its record an import from before #907 can have
/// written a skill. A skill older than that was there before the import,
/// which kept it, so it is not the import's to replace or delete.
const LEGACY_WINDOW: Duration = Duration::from_secs(10 * 60);

/// Installs `bundle` under `base`. `taken` names the skills the worker's
/// backends already list, and which of them do.
pub(crate) fn install(
    base: &Path,
    bundle: &SkillBundle,
    taken: &BTreeMap<String, Vec<BackendKind>>,
) -> ImportOutcome {
    bundle.check()?;
    let root = skills_root(base);
    let staging = base.join("staging");
    let failed = |error: io::Error| format!("could not write the skills: {error}");
    fs::create_dir_all(&root).map_err(failed)?;
    recover(base).map_err(failed)?;
    // Read before anything is written, so an inventory from before #907 is
    // rebuilt from the records alone.
    let mut kept = inventory(base).map_err(failed)?;
    if let Some(other) = kept
        .iter()
        .find(|entry| entry.is(&bundle.name, &bundle.source.commit) && !from_same(entry, bundle))
    {
        return Err(format!(
            "{} at commit {} is already imported from {}, and one import cannot come from two \
             folders. Nothing was written",
            bundle.name,
            short(&bundle.source.commit),
            place(&other.source)
        ));
    }
    // Only an interrupted import leaves one behind.
    remove(&staging).map_err(failed)?;
    fs::create_dir(&staging).map_err(failed)?;

    let written = write(&root, &staging, bundle, taken);
    let cleared = remove(&staging);
    let outcome = written.map_err(failed)?;
    cleared.map_err(failed)?;
    // An identical skill no import owns, that this same import's record
    // lists, was written by an earlier attempt whose inventory could not be
    // saved. One the user made is never claimed.
    let recorded = recorded_skills(base, bundle);
    let installed: Vec<String> = outcome
        .iter()
        .filter(|skill| match skill.result {
            SkillResult::Installed => true,
            SkillResult::Unchanged => {
                recorded.contains(&skill.name)
                    && !kept.iter().any(|entry| entry.skills.contains(&skill.name))
            }
            _ => false,
        })
        .map(|skill| skill.name.clone())
        .collect();
    if !installed.is_empty() {
        let unrecorded = |error: io::Error| {
            format!("the skills were installed, but not the record of their source: {error}")
        };
        record(base, bundle).map_err(unrecorded)?;
        claim(&mut kept, bundle, installed);
        save(base, &kept).map_err(unrecorded)?;
    }
    Ok(outcome)
}

/// Whether `entry` was imported from the folder `bundle` comes from.
fn from_same(entry: &InstalledBundle, bundle: &SkillBundle) -> bool {
    entry.source.same_folder(&bundle.source)
}

fn short(commit: &str) -> String {
    commit.chars().take(12).collect()
}

/// Adds `skills` to the entry of `bundle` in `kept`.
fn claim(kept: &mut Vec<InstalledBundle>, bundle: &SkillBundle, skills: Vec<String>) {
    let entry = match kept
        .iter()
        .position(|entry| entry.is(&bundle.name, &bundle.source.commit) && from_same(entry, bundle))
    {
        Some(at) => &mut kept[at],
        None => {
            kept.push(InstalledBundle {
                name: bundle.name.clone(),
                source: bundle.source.clone(),
                skills: Vec::new(),
            });
            kept.last_mut().expect("just pushed")
        }
    };
    entry.skills.extend(skills);
    entry.skills.sort();
    entry.skills.dedup();
}

/// Why a change found its import gone or replaced since the review.
fn stale(name: &str, commit: &str) -> String {
    format!(
        "{name} at commit {} is no longer installed on this worker; it was updated or removed \
         since. Refresh the list and review again. Nothing was changed",
        short(commit)
    )
}

/// Replaces the skills `name` at `commit` wrote under `base` with the
/// reviewed `bundle` (#907). The newer revision's skills are all staged
/// first. A name it adds that anything else on the worker has refuses the
/// whole update, and a step that fails puts every old skill back, so the
/// installed revision stays usable. `unlisted` names the backends whose
/// skills could not be listed, and why: a name added while one is unknown
/// might be taken, so it refuses the update too.
pub(crate) fn update(
    base: &Path,
    name: &str,
    commit: &str,
    bundle: &SkillBundle,
    taken: &BTreeMap<String, Vec<BackendKind>>,
    unlisted: &[(BackendKind, String)],
) -> ImportOutcome {
    bundle.check()?;
    let failed = |error: io::Error| format!("the update failed and changed nothing: {error}");
    recover(base).map_err(failed)?;
    let mut kept = inventory(base).map_err(failed)?;
    let at = kept
        .iter()
        .position(|entry| entry.is(name, commit))
        .ok_or_else(|| stale(name, commit))?;
    let old = kept[at].clone();
    if !from_same(&old, bundle) {
        return Err(format!(
            "the reviewed revision comes from {}, not from where {name} was imported ({}). \
             Nothing was changed",
            place(&bundle.source),
            place(&old.source)
        ));
    }
    if let Some(other) = kept.iter().enumerate().find(|(index, entry)| {
        *index != at && entry.is(&bundle.name, &bundle.source.commit) && !from_same(entry, bundle)
    }) {
        return Err(format!(
            "{} at commit {} is already imported from {}, and one import cannot come from two \
             folders. Nothing was changed",
            bundle.name,
            short(&bundle.source.commit),
            place(&other.1.source)
        ));
    }
    let root = skills_root(base);
    let mut outcome = Vec::new();
    for skill in &bundle.skills {
        let result = if old.skills.contains(&skill.name) {
            if same(&root.join(&skill.name), skill).unwrap_or(false) {
                SkillResult::Unchanged
            } else {
                SkillResult::Updated
            }
        } else if exists(&root.join(&skill.name)).map_err(failed)? {
            return Err(format!(
                "the newer revision adds {}, and another import of that name is already on \
                 this worker. Nothing was changed",
                skill.name
            ));
        } else if let Some(backends) = taken.get(&skill.name) {
            let names: Vec<&str> = backends.iter().map(|kind| kind.as_str()).collect();
            return Err(format!(
                "the newer revision adds {}, and this worker already has a {} skill of that \
                 name. Nothing was changed",
                skill.name,
                names.join(" and ")
            ));
        } else if let Some((backend, why)) = unlisted.first() {
            return Err(format!(
                "the newer revision adds {}, and {backend} could not list its skills to show the \
                 name is free ({why}). Try again once it can. Nothing was changed",
                skill.name
            ));
        } else {
            SkillResult::Installed
        };
        outcome.push(SkillOutcome {
            name: skill.name.clone(),
            result,
            found_by: Vec::new(),
            readiness: Vec::new(),
        });
    }
    for dropped in &old.skills {
        if !bundle.skills.iter().any(|skill| &skill.name == dropped) {
            outcome.push(SkillOutcome {
                name: dropped.clone(),
                result: SkillResult::Removed,
                found_by: Vec::new(),
                readiness: Vec::new(),
            });
        }
    }

    let staging = base.join("staging");
    remove(&staging).map_err(failed)?;
    fs::create_dir(&staging).map_err(failed)?;
    let staged = bundle
        .skills
        .iter()
        .try_for_each(|skill| stage(&staging.join(&skill.name), skill));
    if let Err(error) = staged {
        let _ = remove(&staging);
        return Err(failed(error));
    }
    let incoming: Vec<(PathBuf, String)> = bundle
        .skills
        .iter()
        .map(|skill| (staging.join(&skill.name), skill.name.clone()))
        .collect();
    let mut swap = Swap::new(base, "replaced").map_err(failed)?;
    let swapped =
        swap.take(&root, &old.skills).and_then(|()| {
            swap.put(&root, &incoming)?;
            kept[at] = InstalledBundle {
                name: bundle.name.clone(),
                source: bundle.source.clone(),
                skills: Vec::new(),
            };
            let mut names: Vec<String> = bundle.skills.iter().map(|s| s.name.clone()).collect();
            // Another entry for this revision, from a plain import of the
            // same folder, is the same import.
            if let Some(other) = kept.iter().enumerate().position(|(index, entry)| {
                index != at && entry.is(&bundle.name, &bundle.source.commit)
            }) {
                names.extend(kept.remove(other).skills);
            }
            claim(&mut kept, bundle, names);
            save(base, &kept)
        });
    let _ = remove(&staging);
    if let Err(error) = swapped {
        return Err(swap.undo(&root, &error, "update"));
    }
    swap.finish();
    // The skills are in place; the license beside them is secondary.
    let _ = record(base, bundle);
    if !kept.iter().any(|entry| entry.is(name, commit)) {
        let _ = remove(&record_dir(base, name, commit));
    }
    Ok(outcome)
}

/// Syncs only if the worker still has the import shown to the owner.
///
/// Call with the runner's import lock held for the entire comparison and write.
pub(crate) fn sync_pin(
    base: &Path,
    expected: Option<&InstalledBundle>,
    bundle: &SkillBundle,
    taken: &BTreeMap<String, Vec<BackendKind>>,
    unlisted: &[(BackendKind, String)],
) -> ImportOutcome {
    bundle.check()?;
    let unavailable = |error: io::Error| format!("cannot verify imported skills: {error}");
    recover(base).map_err(unavailable)?;
    let installed = inventory(base).map_err(unavailable)?;
    let names: Vec<_> = bundle
        .skills
        .iter()
        .map(|skill| skill.name.clone())
        .collect();
    let current = rollout_entry(&bundle.name, &bundle.source, &names, &installed)?;
    if current != expected {
        return Err("the worker's import changed; refresh the rollout before syncing".to_owned());
    }
    match current {
        Some(entry) if entry.source.commit != bundle.source.commit => update(
            base,
            &entry.name,
            &entry.source.commit,
            bundle,
            taken,
            unlisted,
        ),
        _ => install(base, bundle, taken),
    }
}

/// Deletes the skills `name` at `commit` wrote under `base` (#907), and only
/// those. A step that fails puts them all back.
pub(crate) fn uninstall(base: &Path, name: &str, commit: &str) -> ImportOutcome {
    let failed = |error: io::Error| format!("the removal failed and changed nothing: {error}");
    recover(base).map_err(failed)?;
    let mut kept = inventory(base).map_err(failed)?;
    let at = kept
        .iter()
        .position(|entry| entry.is(name, commit))
        .ok_or_else(|| stale(name, commit))?;
    let old = kept.remove(at);
    let root = skills_root(base);
    let mut swap = Swap::new(base, "removing").map_err(failed)?;
    let removed = swap
        .take(&root, &old.skills)
        .and_then(|()| save(base, &kept));
    if let Err(error) = removed {
        return Err(swap.undo(&root, &error, "removal"));
    }
    swap.finish();
    let _ = remove(&record_dir(base, name, commit));
    Ok(old
        .skills
        .into_iter()
        .map(|name| SkillOutcome {
            name,
            result: SkillResult::Removed,
            found_by: Vec::new(),
            readiness: Vec::new(),
        })
        .collect())
}

fn place(source: &threadlane_core::skill_import::BundleSource) -> String {
    if source.path.is_empty() {
        source.repository.clone()
    } else {
        format!("{}/{}", source.repository, source.path)
    }
}

/// Skill directories moved aside, and ones moved into place, so a failed
/// change can be undone.
struct Swap {
    aside: PathBuf,
    taken: Vec<String>,
    put: Vec<String>,
}

impl Swap {
    /// Call after [`recover`], so nothing an interrupted change moved
    /// aside is in the way.
    fn new(base: &Path, aside: &str) -> io::Result<Self> {
        let aside = base.join(aside);
        fs::create_dir_all(&aside)?;
        Ok(Self {
            aside,
            taken: Vec::new(),
            put: Vec::new(),
        })
    }

    /// Moves the skills `names` out of `root`. One already gone is skipped.
    fn take(&mut self, root: &Path, names: &[String]) -> io::Result<()> {
        for name in names {
            let from = root.join(name);
            if exists(&from)? {
                fs::rename(&from, self.aside.join(name))?;
                self.taken.push(name.clone());
            }
        }
        Ok(())
    }

    /// Moves staged skills into `root`.
    fn put(&mut self, root: &Path, staged: &[(PathBuf, String)]) -> io::Result<()> {
        for (from, name) in staged {
            fs::rename(from, root.join(name))?;
            self.put.push(name.clone());
        }
        Ok(())
    }

    /// Puts back what was there before, after `error` stopped the `what`,
    /// and says why it stopped. A skill that cannot be put back stays
    /// aside, and the answer says where.
    fn undo(self, root: &Path, error: &io::Error, what: &str) -> String {
        let mut restored = true;
        for name in &self.put {
            restored &= remove(&root.join(name)).is_ok();
        }
        for name in &self.taken {
            restored &= fs::rename(self.aside.join(name), root.join(name)).is_ok();
        }
        if restored {
            let _ = remove(&self.aside);
            format!("the {what} failed and changed nothing: {error}")
        } else {
            format!(
                "the {what} failed ({error}), and some installed skills could not be put \
                 back; they are kept in {}",
                self.aside.display()
            )
        }
    }

    fn finish(self) {
        let _ = remove(&self.aside);
    }
}

/// Finishes what an interrupted update or removal left under `base`. A
/// skill it moved aside and never replaced goes back. Anything else aside is
/// kept under a new name, never deleted, since which revision was meant
/// cannot be told. Only call it while no other change can run: the
/// runner's import lock is held, or the runner is starting.
pub(crate) fn recover(base: &Path) -> io::Result<()> {
    let root = skills_root(base);
    for aside in [base.join("replaced"), base.join("removing")] {
        if !exists(&aside)? {
            continue;
        }
        for entry in fs::read_dir(&aside)? {
            let entry = entry?;
            let target = root.join(entry.file_name());
            if !exists(&target)? {
                fs::create_dir_all(&root)?;
                fs::rename(entry.path(), target)?;
            }
        }
        if fs::read_dir(&aside)?.next().is_some() {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |since| since.as_nanos());
            fs::rename(&aside, aside.with_extension(format!("interrupted-{nanos}")))?;
        } else {
            remove(&aside)?;
        }
    }
    Ok(())
}

/// Which import wrote which skill under `base`, for the machine report
/// (#907). A skill whose directory is gone, deleted by hand, is left out.
/// Imports from before #907 have no inventory; it is rebuilt from their
/// records, the first import to name a skill having written it.
///
/// Only reads: it never finishes an interrupted change, so a report read
/// while a change runs cannot undo it.
pub(crate) fn inventory(base: &Path) -> io::Result<Vec<InstalledBundle>> {
    inventory_within(base, LEGACY_WINDOW)
}

fn inventory_within(base: &Path, window: Duration) -> io::Result<Vec<InstalledBundle>> {
    // The live directories may reach the new revision before installed.json.
    // Recovery preserves both sets when it cannot tell which one committed.
    // Keep inventory (and therefore further writes) unavailable until the
    // owner reconciles the live files and moves the recovery archive aside.
    match fs::read_dir(base) {
        Ok(entries) => {
            for entry in entries {
                let entry = entry?;
                let name = entry.file_name();
                let name = name.to_string_lossy();
                if name == "replaced" || name.starts_with("replaced.interrupted-") {
                    return Err(io::Error::other(format!(
                        "skill replacement is unfinished or needs reconciliation: {}",
                        entry.path().display()
                    )));
                }
            }
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    let mut kept: Vec<InstalledBundle> = match fs::read(base.join(INVENTORY)) {
        Ok(data) => serde_json::from_slice(&data).map_err(io::Error::other)?,
        Err(error) if error.kind() == io::ErrorKind::NotFound => from_records(base, window)?,
        Err(error) => return Err(error),
    };
    let root = skills_root(base);
    for entry in &mut kept {
        entry.skills.retain(|name| {
            threadlane_core::skill_import::valid_skill_name(name)
                && fs::symlink_metadata(root.join(name)).is_ok()
        });
    }
    kept.retain(|entry| !entry.skills.is_empty());
    Ok(kept)
}

/// Rebuilds the inventory from the records imports before #907 kept. A
/// record names every skill of its bundle, also ones the import kept as
/// they were, so a skill is claimed only if its directory was made at
/// most `window` before the record. Where creation times are not kept,
/// none is claimed: such a skill stays, unmanaged, rather than be deleted
/// by mistake.
fn from_records(base: &Path, window: Duration) -> io::Result<Vec<InstalledBundle>> {
    let root = skills_root(base);
    let made = |path: &Path| {
        fs::symlink_metadata(path)
            .and_then(|meta| meta.created())
            .ok()
    };
    let mut records = Vec::new();
    match fs::read_dir(base.join("bundles")) {
        Ok(dirs) => {
            for dir in dirs {
                let file = dir?.path().join("source.json");
                let Ok(data) = fs::read(&file) else { continue };
                let Ok(record) = serde_json::from_slice::<InstalledBundle>(&data) else {
                    continue;
                };
                let written = fs::metadata(&file).and_then(|m| m.modified()).ok();
                let since = made(&file).and_then(|made| made.checked_sub(window));
                records.push((written, since, record));
            }
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    records.sort_by_key(|record| record.0);
    let mut claimed = std::collections::BTreeSet::new();
    let mut kept = Vec::new();
    for (_, since, mut record) in records {
        record.skills.retain(|name| {
            // Named first by this record, so no later import may claim it.
            if !claimed.insert(name.clone()) {
                return false;
            }
            let path = root.join(name);
            match (since, made(&path)) {
                (Some(since), Some(skill)) => skill >= since,
                // Gone: the inventory leaves it out anyway.
                _ => !exists(&path).unwrap_or(true),
            }
        });
        record.skills.sort();
        kept.push(record);
    }
    Ok(kept)
}

fn save(base: &Path, kept: &[InstalledBundle]) -> io::Result<()> {
    let draft = base.join(format!("{INVENTORY}.draft"));
    let data = serde_json::to_vec_pretty(kept).map_err(io::Error::other)?;
    fs::write(&draft, data)?;
    fs::rename(draft, base.join(INVENTORY))
}

/// The skills the record of `bundle`'s own import names, if one was kept.
fn recorded_skills(base: &Path, bundle: &SkillBundle) -> Vec<String> {
    fs::read(record_dir(base, &bundle.name, &bundle.source.commit).join("source.json"))
        .ok()
        .and_then(|data| serde_json::from_slice::<InstalledBundle>(&data).ok())
        .filter(|record| {
            record.source.same_folder(&bundle.source)
                && record.source.commit == bundle.source.commit
        })
        .map(|record| record.skills)
        .unwrap_or_default()
}

fn record_dir(base: &Path, name: &str, commit: &str) -> PathBuf {
    base.join("bundles")
        .join(format!("{name}-{}", short(commit)))
}

fn write(
    root: &Path,
    staging: &Path,
    bundle: &SkillBundle,
    taken: &BTreeMap<String, Vec<BackendKind>>,
) -> io::Result<Vec<SkillOutcome>> {
    let mut outcome = Vec::new();
    let mut ready = Vec::new();
    // Everything is staged before the first skill is moved into place.
    for skill in &bundle.skills {
        let target = root.join(&skill.name);
        let result = if exists(&target)? {
            if same(&target, skill)? {
                SkillResult::Unchanged
            } else {
                SkillResult::Kept {
                    reason: "a different import of that name is already on this worker".to_owned(),
                }
            }
        } else if let Some(backends) = taken.get(&skill.name) {
            let names: Vec<&str> = backends.iter().map(|kind| kind.as_str()).collect();
            SkillResult::Kept {
                reason: format!(
                    "this worker already has a {} skill of that name",
                    names.join(" and ")
                ),
            }
        } else {
            stage(&staging.join(&skill.name), skill)?;
            ready.push((staging.join(&skill.name), target));
            SkillResult::Installed
        };
        outcome.push(SkillOutcome {
            name: skill.name.clone(),
            result,
            found_by: Vec::new(),
            readiness: Vec::new(),
        });
    }
    for (from, to) in ready {
        fs::rename(from, to)?;
    }
    Ok(outcome)
}

fn stage(dir: &Path, skill: &BundleSkill) -> io::Result<()> {
    fs::create_dir(dir)?;
    for file in &skill.files {
        let path = dir.join(&file.path);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut options = OpenOptions::new();
        // Fails if two paths are one file on this file system.
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            options.mode(if file.executable { 0o755 } else { 0o644 });
        }
        options.open(&path)?.write_all(&file.data)?;
    }
    Ok(())
}

/// Whether `dir` holds exactly the files of `skill`.
fn same(dir: &Path, skill: &BundleSkill) -> io::Result<bool> {
    if !fs::symlink_metadata(dir)?.is_dir() {
        return Ok(false);
    }
    let mut count = 0;
    let mut dirs = vec![dir.to_path_buf()];
    while let Some(next) = dirs.pop() {
        for entry in fs::read_dir(next)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            if kind.is_dir() {
                dirs.push(entry.path());
            } else if kind.is_file() {
                count += 1;
            } else {
                return Ok(false);
            }
        }
    }
    if count != skill.files.len() {
        return Ok(false);
    }
    for file in &skill.files {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            match fs::metadata(dir.join(&file.path)) {
                Ok(meta) if (meta.permissions().mode() & 0o111 != 0) != file.executable => {
                    return Ok(false);
                }
                _ => {}
            }
        }
        match fs::read(dir.join(&file.path)) {
            Ok(data) if data == *file.data => {}
            Ok(_) => return Ok(false),
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
            Err(error) => return Err(error),
        }
    }
    Ok(true)
}

/// Keeps the source, the license and its text beside the skills.
fn record(base: &Path, bundle: &SkillBundle) -> io::Result<()> {
    let dir = record_dir(base, &bundle.name, &bundle.source.commit);
    fs::create_dir_all(&dir)?;
    let names: Vec<&str> = bundle.skills.iter().map(|s| s.name.as_str()).collect();
    let source = serde_json::json!({
        "name": bundle.name,
        "source": bundle.source,
        "license": bundle.license,
        "skills": names,
    });
    fs::write(dir.join("source.json"), format!("{source:#}\n"))?;
    if let Some(text) = &bundle.license_text {
        fs::write(dir.join("LICENSE"), text)?;
    }
    Ok(())
}

/// Whether anything, even a broken link, has the name `path`.
fn exists(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

fn remove(dir: &Path) -> io::Result<()> {
    match fs::remove_dir_all(dir) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use threadlane_core::skill_import::{BundleSource, SkillFile};

    fn skill(name: &str, files: &[(&str, &str, bool)]) -> BundleSkill {
        BundleSkill {
            name: name.into(),
            files: files
                .iter()
                .map(|(path, data, executable)| SkillFile {
                    path: (*path).into(),
                    executable: *executable,
                    data: data.as_bytes().into(),
                })
                .collect(),
        }
    }

    fn bundle(skills: Vec<BundleSkill>) -> SkillBundle {
        SkillBundle {
            name: "testing".into(),
            source: BundleSource {
                repository: "acme/plugins".into(),
                path: String::new(),
                commit: "c".repeat(40),
                reference: None,
            },
            license: Some("MIT".into()),
            license_text: Some("MIT License".into()),
            skills,
        }
    }

    fn results(outcome: ImportOutcome) -> Vec<SkillResult> {
        outcome.unwrap().into_iter().map(|s| s.result).collect()
    }

    #[test]
    fn skills_are_written_once_with_their_source_and_never_run() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().join("imported-skills");
        let marker = dir.path().join("ran");
        let script = format!("#!/bin/sh\ntouch '{}'\n", marker.display());
        let reviewed = bundle(vec![skill(
            "junit",
            &[
                ("SKILL.md", "# JUnit", false),
                ("bin/run.sh", &script, true),
            ],
        )]);
        assert_eq!(
            results(install(&base, &reviewed, &BTreeMap::new())),
            [SkillResult::Installed]
        );
        let installed = base.join("skills/junit");
        assert_eq!(
            fs::read_to_string(installed.join("SKILL.md")).unwrap(),
            "# JUnit"
        );
        assert_eq!(
            fs::read_to_string(installed.join("bin/run.sh")).unwrap(),
            script
        );
        assert!(!marker.exists(), "an import runs nothing");
        assert!(!base.join("staging").exists());
        let record = base.join("bundles/testing-cccccccccccc");
        let source = fs::read_to_string(record.join("source.json")).unwrap();
        assert!(source.contains(&"c".repeat(40)), "{source}");
        assert_eq!(
            fs::read_to_string(record.join("LICENSE")).unwrap(),
            "MIT License"
        );
        assert_eq!(
            results(install(&base, &reviewed, &BTreeMap::new())),
            [SkillResult::Unchanged]
        );
    }

    #[test]
    fn what_exists_is_kept_and_the_rest_is_installed() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path();
        fs::create_dir_all(base.join("skills/edited")).unwrap();
        fs::write(base.join("skills/edited/SKILL.md"), "mine").unwrap();
        let taken = BTreeMap::from([("personal".to_owned(), vec![BackendKind::Codex])]);
        let outcome = results(install(
            base,
            &bundle(vec![
                skill("edited", &[("SKILL.md", "theirs", false)]),
                skill("personal", &[("SKILL.md", "theirs", false)]),
                skill("fresh", &[("SKILL.md", "theirs", false)]),
            ]),
            &taken,
        ));
        assert!(matches!(outcome[0], SkillResult::Kept { .. }));
        let SkillResult::Kept { reason } = &outcome[1] else {
            panic!("{outcome:?}")
        };
        assert!(reason.contains("codex"), "{reason}");
        assert_eq!(outcome[2], SkillResult::Installed);
        assert_eq!(
            fs::read_to_string(base.join("skills/edited/SKILL.md")).unwrap(),
            "mine"
        );
        assert!(!base.join("skills/personal").exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_with_the_skills_name_is_neither_followed_nor_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().join("base");
        fs::create_dir_all(base.join("skills")).unwrap();
        let outside = dir.path().join("outside");
        std::os::unix::fs::symlink(&outside, base.join("skills/junit")).unwrap();
        let outcome = results(install(
            &base,
            &bundle(vec![skill("junit", &[("SKILL.md", "x", false)])]),
            &BTreeMap::new(),
        ));
        assert!(matches!(outcome[0], SkillResult::Kept { .. }));
        assert!(!outside.exists());
    }

    #[test]
    fn an_unsafe_path_writes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().join("base");
        let outcome = install(
            &base,
            &bundle(vec![
                skill("good", &[("SKILL.md", "x", false)]),
                skill(
                    "bad",
                    &[("SKILL.md", "x", false), ("../../evil", "x", false)],
                ),
            ]),
            &BTreeMap::new(),
        );
        assert!(outcome.unwrap_err().contains("unsafe path"));
        assert!(!base.exists());
    }

    fn at(digit: char, skills: Vec<BundleSkill>) -> SkillBundle {
        let mut bundle = bundle(skills);
        bundle.source.commit = digit.to_string().repeat(40);
        bundle
    }

    fn read(base: &Path, path: &str) -> String {
        fs::read_to_string(base.join("skills").join(path)).unwrap()
    }

    #[test]
    fn an_update_replaces_only_its_own_skills_with_the_reviewed_revision() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path();
        let old = at(
            'a',
            vec![
                skill("junit", &[("SKILL.md", "old junit", false)]),
                skill("pytest", &[("SKILL.md", "old pytest", false)]),
                skill("same", &[("SKILL.md", "same", false)]),
            ],
        );
        install(base, &old, &BTreeMap::new()).unwrap();
        // Another import, and the user's own skill, are left alone.
        let other = SkillBundle {
            name: "other".into(),
            ..at('d', vec![skill("other", &[("SKILL.md", "other", false)])])
        };
        install(base, &other, &BTreeMap::new()).unwrap();
        let newer = at(
            'b',
            vec![
                skill("junit", &[("SKILL.md", "new junit", false)]),
                skill("same", &[("SKILL.md", "same", false)]),
                skill("fresh", &[("SKILL.md", "fresh", false)]),
            ],
        );
        let outcome = update(
            base,
            "testing",
            &"a".repeat(40),
            &newer,
            &BTreeMap::new(),
            &[],
        )
        .unwrap();
        let results: Vec<(&str, &SkillResult)> = outcome
            .iter()
            .map(|skill| (skill.name.as_str(), &skill.result))
            .collect();
        assert_eq!(
            results,
            [
                ("junit", &SkillResult::Updated),
                ("same", &SkillResult::Unchanged),
                ("fresh", &SkillResult::Installed),
                ("pytest", &SkillResult::Removed),
            ]
        );
        assert_eq!(read(base, "junit/SKILL.md"), "new junit");
        assert_eq!(read(base, "fresh/SKILL.md"), "fresh");
        assert_eq!(read(base, "other/SKILL.md"), "other");
        assert!(!base.join("skills/pytest").exists());
        assert!(!base.join("replaced").exists() && !base.join("staging").exists());
        let kept = inventory(base).unwrap();
        assert_eq!(kept.len(), 2, "{kept:?}");
        let testing = kept.iter().find(|entry| entry.name == "testing").unwrap();
        assert_eq!(testing.source.commit, "b".repeat(40));
        assert_eq!(testing.skills, ["fresh", "junit", "same"]);
        assert!(base.join("bundles/testing-bbbbbbbbbbbb/LICENSE").exists());
        assert!(!base.join("bundles/testing-aaaaaaaaaaaa").exists());

        // The review was of the revision now gone: stale, nothing changes.
        let stale = update(
            base,
            "testing",
            &"a".repeat(40),
            &newer,
            &BTreeMap::new(),
            &[],
        );
        assert!(stale.unwrap_err().contains("no longer installed"));
        assert_eq!(read(base, "junit/SKILL.md"), "new junit");
    }

    #[test]
    fn an_update_that_cannot_finish_leaves_the_installed_revision() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path();
        let old = at('a', vec![skill("junit", &[("SKILL.md", "old", false)])]);
        install(base, &old, &BTreeMap::new()).unwrap();
        let unchanged = |base: &Path| {
            assert_eq!(read(base, "junit/SKILL.md"), "old");
            let kept = inventory(base).unwrap();
            assert_eq!(kept[0].source.commit, "a".repeat(40));
            assert_eq!(kept[0].skills, ["junit"]);
        };
        let commit = "a".repeat(40);
        // A new name a provider already has refuses the whole update.
        let adds = at(
            'b',
            vec![
                skill("junit", &[("SKILL.md", "new", false)]),
                skill("mine", &[("SKILL.md", "theirs", false)]),
            ],
        );
        let taken = BTreeMap::from([("mine".to_owned(), vec![BackendKind::Claude])]);
        let refused = update(base, "testing", &commit, &adds, &taken, &[]).unwrap_err();
        assert!(refused.contains("claude skill"), "{refused}");
        unchanged(base);
        // So does a new name while a provider's skills could not be listed.
        let unlisted = [(BackendKind::Claude, "listing timed out".to_owned())];
        let refused =
            update(base, "testing", &commit, &adds, &BTreeMap::new(), &unlisted).unwrap_err();
        assert!(refused.contains("could not list"), "{refused}");
        unchanged(base);
        // So does one another import wrote, or the user made.
        fs::create_dir_all(base.join("skills/mine")).unwrap();
        let refused = update(base, "testing", &commit, &adds, &BTreeMap::new(), &[]).unwrap_err();
        assert!(refused.contains("another import"), "{refused}");
        unchanged(base);
        // A revision from another folder.
        let mut moved = at('b', vec![skill("junit", &[("SKILL.md", "new", false)])]);
        moved.source.path = "elsewhere".into();
        let refused = update(base, "testing", &commit, &moved, &BTreeMap::new(), &[]).unwrap_err();
        assert!(refused.contains("not from where"), "{refused}");
        unchanged(base);
        // An unsafe revision is refused before anything is written.
        let unsafe_files = at(
            'b',
            vec![skill(
                "junit",
                &[("SKILL.md", "new", false), ("../evil", "x", false)],
            )],
        );
        assert!(
            update(
                base,
                "testing",
                &commit,
                &unsafe_files,
                &BTreeMap::new(),
                &[]
            )
            .is_err()
        );
        unchanged(base);
        // The new skills are in place but the inventory cannot be saved:
        // they are taken out and every old skill is put back.
        let newer = at('b', vec![skill("junit", &[("SKILL.md", "new", false)])]);
        fs::create_dir(base.join("installed.json.draft")).unwrap();
        let failed = update(base, "testing", &commit, &newer, &BTreeMap::new(), &[]).unwrap_err();
        assert!(failed.contains("changed nothing"), "{failed}");
        unchanged(base);
        assert!(!base.join("replaced").exists());
        fs::remove_dir(base.join("installed.json.draft")).unwrap();
        // An update that adds no name needs no listing.
        assert!(
            update(
                base,
                "testing",
                &commit,
                &newer,
                &BTreeMap::new(),
                &unlisted
            )
            .is_ok()
        );
        assert_eq!(read(base, "junit/SKILL.md"), "new");
    }

    #[test]
    fn a_removal_deletes_only_that_imports_skills() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path();
        install(
            base,
            &at(
                'a',
                vec![
                    skill("junit", &[("SKILL.md", "x", false)]),
                    skill("pytest", &[("SKILL.md", "y", false)]),
                ],
            ),
            &BTreeMap::new(),
        )
        .unwrap();
        let other = SkillBundle {
            name: "other".into(),
            ..at('d', vec![skill("other", &[("SKILL.md", "o", false)])])
        };
        install(base, &other, &BTreeMap::new()).unwrap();
        fs::create_dir_all(base.join("skills/mine")).unwrap();

        let stale = uninstall(base, "testing", &"b".repeat(40)).unwrap_err();
        assert!(stale.contains("no longer installed"), "{stale}");
        assert!(base.join("skills/junit").exists());

        let removed = uninstall(base, "testing", &"a".repeat(40)).unwrap();
        assert!(
            removed
                .iter()
                .all(|skill| skill.result == SkillResult::Removed)
        );
        assert_eq!(removed.len(), 2);
        assert!(!base.join("skills/junit").exists());
        assert!(!base.join("skills/pytest").exists());
        assert!(base.join("skills/other").exists());
        assert!(base.join("skills/mine").exists());
        assert!(!base.join("bundles/testing-aaaaaaaaaaaa").exists());
        let kept = inventory(base).unwrap();
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].name, "other");
    }

    #[test]
    fn imports_from_before_the_inventory_are_found_from_their_records() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path();
        install(
            base,
            &at('a', vec![skill("junit", &[("SKILL.md", "x", false)])]),
            &BTreeMap::new(),
        )
        .unwrap();
        // As #884 left it: records, no inventory, and a skill deleted by hand.
        fs::remove_file(base.join(INVENTORY)).unwrap();
        let record = base.join("bundles/testing-aaaaaaaaaaaa/source.json");
        let mut source: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&record).unwrap()).unwrap();
        source["skills"] = serde_json::json!(["junit", "deleted"]);
        fs::write(&record, source.to_string()).unwrap();

        let kept = inventory(base).unwrap();
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].skills, ["junit"]);
        assert_eq!(kept[0].source.reference, None);
        uninstall(base, "testing", &"a".repeat(40)).unwrap();
        assert!(!base.join("skills/junit").exists());
        assert!(inventory(base).unwrap().is_empty());
    }

    #[test]
    fn an_interrupted_change_is_put_back_before_the_next_one() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path();
        install(
            base,
            &at('a', vec![skill("junit", &[("SKILL.md", "old", false)])]),
            &BTreeMap::new(),
        )
        .unwrap();
        // Stopped after moving the skill aside, before anything replaced it.
        fs::create_dir(base.join("replaced")).unwrap();
        fs::rename(base.join("skills/junit"), base.join("replaced/junit")).unwrap();
        // Reading the inventory for a report, perhaps while a change runs,
        // moves nothing back.
        assert!(inventory(base).is_err());
        assert!(base.join("replaced/junit").exists());
        assert!(!base.join("skills/junit").exists());
        // The next change, or the runner starting, puts it back first.
        recover(base).unwrap();
        let kept = inventory(base).unwrap();
        assert_eq!(kept[0].skills, ["junit"], "put back, not lost");
        assert_eq!(read(base, "junit/SKILL.md"), "old");
        assert!(!base.join("replaced").exists());
        // A backup whose skill was already replaced is kept, not deleted.
        fs::create_dir_all(base.join("removing/junit")).unwrap();
        fs::write(base.join("removing/junit/SKILL.md"), "backup").unwrap();
        uninstall(base, "testing", &"a".repeat(40)).unwrap();
        let kept_aside = fs::read_dir(base)
            .unwrap()
            .filter_map(Result::ok)
            .any(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with("removing.interrupted-")
            });
        assert!(kept_aside);
    }

    #[test]
    fn a_pin_for_an_empty_worker_refuses_a_late_disjoint_import_and_allows_a_rename() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path();
        let taken = BTreeMap::new();
        let mut older = at('a', vec![skill("old", &[("SKILL.md", "old", false)])]);
        older.source.repository = "ACME/Plugins".into();
        let mut pin = at('b', vec![skill("new", &[("SKILL.md", "new", false)])]);
        pin.source.repository = "acme/plugins".into();
        pin.name = "renamed".into();

        install(base, &older, &taken).unwrap();
        let shown = inventory(base).unwrap().pop().unwrap();
        assert!(
            sync_pin(base, None, &pin, &taken, &[])
                .unwrap_err()
                .contains("import changed")
        );
        assert_eq!(read(base, "old/SKILL.md"), "old");
        assert!(!base.join("skills/new").exists());
        assert_eq!(inventory(base).unwrap(), std::slice::from_ref(&shown));

        sync_pin(base, Some(&shown), &pin, &taken, &[]).unwrap();
        assert!(!base.join("skills/old").exists());
        assert_eq!(read(base, "new/SKILL.md"), "new");
        assert_eq!(inventory(base).unwrap()[0].name, "renamed");
    }

    #[test]
    fn a_pin_refuses_a_stale_removal_warning_even_at_the_same_commit() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path();
        let taken = BTreeMap::new();
        let shared = skill("junit", &[("SKILL.md", "shared", false)]);
        let late = skill("pytest", &[("SKILL.md", "late", false)]);
        let original = at('a', vec![shared.clone(), late]);
        let existing = BTreeMap::from([("pytest".to_owned(), vec![BackendKind::Claude])]);
        let partial = install(base, &original, &existing).unwrap();
        assert!(matches!(partial[1].result, SkillResult::Kept { .. }));
        let warning = inventory(base).unwrap().pop().unwrap();

        // An ordinary retry at the same commit can finish an earlier partial import.
        install(base, &original, &taken).unwrap();
        let pin = at('b', vec![shared]);
        assert!(
            sync_pin(base, Some(&warning), &pin, &taken, &[])
                .unwrap_err()
                .contains("import changed")
        );
        assert_eq!(read(base, "pytest/SKILL.md"), "late");
        assert_eq!(
            inventory(base).unwrap()[0].source.commit,
            original.source.commit
        );
    }

    #[test]
    fn interrupted_replacement_cannot_report_the_old_revision_as_current() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path();
        let old = at('a', vec![skill("junit", &[("SKILL.md", "old", false)])]);
        install(base, &old, &BTreeMap::new()).unwrap();
        let recorded_before = fs::read(base.join(INVENTORY)).unwrap();

        // The replacement moved its new files into place, then stopped
        // before the atomic inventory write.
        fs::create_dir(base.join("replaced")).unwrap();
        fs::rename(base.join("skills/junit"), base.join("replaced/junit")).unwrap();
        fs::create_dir(base.join("skills/junit")).unwrap();
        fs::write(base.join("skills/junit/SKILL.md"), "new").unwrap();
        assert!(inventory(base).is_err());
        recover(base).unwrap();
        recover(base).unwrap();
        let archived = fs::read_dir(base)
            .unwrap()
            .map(|entry| entry.unwrap())
            .find(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with("replaced.interrupted-")
            })
            .expect("old revision is preserved");
        assert_eq!(
            fs::read_to_string(archived.path().join("junit/SKILL.md")).unwrap(),
            "old"
        );
        assert_eq!(read(base, "junit/SKILL.md"), "new");
        assert_eq!(fs::read(base.join(INVENTORY)).unwrap(), recorded_before);
        assert!(
            inventory(base)
                .unwrap_err()
                .to_string()
                .contains("needs reconciliation")
        );
        assert!(install(base, &old, &BTreeMap::new()).is_err());
        assert!(uninstall(base, &old.name, &old.source.commit).is_err());
        assert_eq!(read(base, "junit/SKILL.md"), "new");
    }

    #[cfg(unix)]
    #[test]
    fn a_mode_change_alone_is_an_update() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path();
        install(
            base,
            &at(
                'a',
                vec![skill(
                    "junit",
                    &[("SKILL.md", "x", false), ("run.sh", "y", false)],
                )],
            ),
            &BTreeMap::new(),
        )
        .unwrap();
        let newer = at(
            'b',
            vec![skill(
                "junit",
                &[("SKILL.md", "x", false), ("run.sh", "y", true)],
            )],
        );
        let outcome = update(
            base,
            "testing",
            &"a".repeat(40),
            &newer,
            &BTreeMap::new(),
            &[],
        )
        .unwrap();
        assert_eq!(outcome[0].result, SkillResult::Updated);
    }

    #[test]
    fn one_import_cannot_come_from_two_folders() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path();
        let mut one = at('a', vec![skill("junit", &[("SKILL.md", "x", false)])]);
        one.source.path = "plugins/one".into();
        install(base, &one, &BTreeMap::new()).unwrap();
        let mut two = at('a', vec![skill("pytest", &[("SKILL.md", "y", false)])]);
        two.source.path = "plugins/two".into();
        let refused = install(base, &two, &BTreeMap::new()).unwrap_err();
        assert!(refused.contains("plugins/one"), "{refused}");
        assert!(!base.join("skills/pytest").exists());
        let kept = inventory(base).unwrap();
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].skills, ["junit"]);
        assert_eq!(kept[0].source.path, "plugins/one");
    }

    #[test]
    fn a_skill_older_than_its_legacy_record_stays_unmanaged() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path();
        // The user's own skill, from before the import.
        fs::create_dir_all(base.join("skills/mine")).unwrap();
        if fs::metadata(base.join("skills/mine"))
            .and_then(|meta| meta.created())
            .is_err()
        {
            // No creation times here, so nothing would be claimed.
            return;
        }
        std::thread::sleep(Duration::from_millis(600));
        install(
            base,
            &at(
                'a',
                vec![
                    skill("mine", &[("SKILL.md", "theirs", false)]),
                    skill("fresh", &[("SKILL.md", "x", false)]),
                ],
            ),
            &BTreeMap::new(),
        )
        .unwrap();
        // As #884 left it: a record naming both, no inventory.
        fs::remove_file(base.join(INVENTORY)).unwrap();
        let record = base.join("bundles/testing-aaaaaaaaaaaa/source.json");
        assert!(fs::read_to_string(&record).unwrap().contains("mine"));
        let kept = inventory_within(base, Duration::from_millis(200)).unwrap();
        assert_eq!(kept[0].skills, ["fresh"]);
    }

    #[test]
    fn an_import_whose_inventory_was_not_saved_is_claimed_on_retry() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path();
        // An earlier import's inventory is there, and stays authoritative.
        let earlier = SkillBundle {
            name: "other".into(),
            ..at('d', vec![skill("other", &[("SKILL.md", "o", false)])])
        };
        install(base, &earlier, &BTreeMap::new()).unwrap();
        let reviewed = at('a', vec![skill("junit", &[("SKILL.md", "x", false)])]);
        fs::create_dir_all(base.join("installed.json.draft")).unwrap();
        assert!(install(base, &reviewed, &BTreeMap::new()).is_err());
        fs::remove_dir(base.join("installed.json.draft")).unwrap();
        assert_eq!(
            results(install(base, &reviewed, &BTreeMap::new())),
            [SkillResult::Unchanged]
        );
        let kept = inventory(base).unwrap();
        let testing = kept.iter().find(|entry| entry.name == "testing").unwrap();
        assert_eq!(testing.skills, ["junit"]);
        // An identical skill another import owns stays that import's.
        let twin = SkillBundle {
            name: "twin".into(),
            ..at('d', vec![skill("junit", &[("SKILL.md", "x", false)])])
        };
        install(base, &twin, &BTreeMap::new()).unwrap();
        let kept = inventory(base).unwrap();
        assert_eq!(kept.len(), 2, "{kept:?}");
        assert!(kept.iter().all(|entry| entry.name != "twin"));
    }
}
