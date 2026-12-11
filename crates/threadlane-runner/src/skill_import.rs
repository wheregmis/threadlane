//! Writing reviewed skills into the space's own directory (#884).
//!
//! `<base>/skills/<name>` holds each skill and `<base>/bundles` a record of
//! where it came from. Files are only written, never run, and nothing that
//! exists is replaced: a skill is written to a staging directory and then
//! moved to a name that is free.

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{self, Write as _};
use std::path::Path;

use threadlane_core::model::BackendKind;
use threadlane_core::skill_import::{
    BundleSkill, ImportOutcome, SkillBundle, SkillOutcome, SkillResult, skills_root,
};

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
    // Only an interrupted import leaves one behind.
    remove(&staging).map_err(failed)?;
    fs::create_dir(&staging).map_err(failed)?;

    let written = write(&root, &staging, bundle, taken);
    let cleared = remove(&staging);
    let outcome = written.map_err(failed)?;
    cleared.map_err(failed)?;
    if outcome
        .iter()
        .any(|skill| skill.result == SkillResult::Installed)
    {
        record(base, bundle).map_err(|error| {
            format!("the skills were installed, but not the record of their source: {error}")
        })?;
    }
    Ok(outcome)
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
    let commit = &bundle.source.commit[..12];
    let dir = base
        .join("bundles")
        .join(format!("{}-{commit}", bundle.name));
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
}
