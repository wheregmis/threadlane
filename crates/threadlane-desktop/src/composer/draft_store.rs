//! Text-only, desktop-local draft persistence.
use std::collections::BTreeMap;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use threadlane_client::{PairedHub, Reach};

use super::{AppState, Destination};

const FILE: &str = "desktop-drafts.json";
type Drafts = BTreeMap<String, BTreeMap<String, String>>;

#[derive(Debug, Default)]
pub(super) struct DraftStore {
    pairings: BTreeMap<String, String>,
    path: Option<PathBuf>,
    texts: Drafts,
    dirty: bool,
}

impl Destination {
    pub(super) fn space(&self) -> &str {
        match self {
            Self::Lead(space, _) | Self::Task(space, _) => space,
        }
    }
}

impl DraftStore {
    pub(super) fn pairing(&self, destination: &Destination) -> Option<&String> {
        self.pairings.get(destination.space())
    }

    fn load(dir: &Path) -> io::Result<Self> {
        let path = dir.join(FILE);
        let texts = match std::fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes)?,
            Err(err) if err.kind() == io::ErrorKind::NotFound => Drafts::new(),
            Err(err) => return Err(err),
        };
        Ok(Self {
            path: Some(path),
            texts,
            ..Self::default()
        })
    }

    fn update(&mut self, key: (String, String), text: &str) -> bool {
        let (scope, conversation) = key;
        if text.is_empty() {
            let Some(conversations) = self.texts.get_mut(&scope) else {
                return false;
            };
            if conversations.remove(&conversation).is_none() {
                return false;
            }
            if conversations.is_empty() {
                self.texts.remove(&scope);
            }
        } else {
            let current = self
                .texts
                .entry(scope)
                .or_default()
                .entry(conversation)
                .or_default();
            if current.as_str() == text {
                return false;
            }
            text.clone_into(current);
        }
        self.dirty = true;
        true
    }

    fn write(&mut self) -> io::Result<()> {
        if !self.dirty {
            return Ok(());
        }
        let Some(path) = &self.path else {
            return Ok(());
        };
        let root = path.parent().expect("draft file in the client directory");
        std::fs::create_dir_all(root)?;
        // NamedTempFile is created with private permissions and persisted by
        // atomic rename, so a failed write cannot truncate the previous draft.
        let mut tmp = tempfile::NamedTempFile::new_in(root)?;
        serde_json::to_writer(&mut tmp, &self.texts)?;
        tmp.flush()?;
        tmp.persist(path).map_err(|err| err.error)?;
        self.dirty = false;
        Ok(())
    }
}

pub(super) fn identity(hub: &PairedHub) -> String {
    // Include the endpoint explicitly; remote address hints can change without
    // changing identity. The pairing id changes on an explicit re-enrollment.
    let endpoint = match &hub.reach {
        Reach::Socket { socket } => format!("unix:{}", socket.display()),
        Reach::Iroh { hub, .. } => format!("iroh:{hub}"),
    };
    serde_json::json!([hub.name, hub.pairing_id, endpoint]).to_string()
}

impl AppState {
    /// Load drafts only for this desktop's client directory.
    pub fn load_local_drafts(&mut self, hubs: &[PairedHub]) {
        if let Some(dir) = self.client_dir() {
            match DraftStore::load(dir) {
                Ok(disk) => self.composer.disk = disk,
                Err(error) => eprintln!("threadlane-desktop: could not read drafts: {error}"),
            }
        }
        self.set_draft_pairings(hubs);
    }

    /// Update the roster used to resolve stable keys, never moving text between pairings.
    pub fn set_draft_pairings(&mut self, hubs: &[PairedHub]) {
        let pairings: BTreeMap<_, _> = hubs
            .iter()
            .map(|hub| (hub.name.clone(), identity(hub)))
            .collect();
        let replaced: Vec<_> = self
            .composer
            .disk
            .pairings
            .iter()
            .filter(|(name, id)| pairings.get(*name) != Some(*id))
            .map(|(name, _)| name.clone())
            .collect();
        for space in replaced {
            self.forget_local_drafts(&space);
        }
        self.composer.disk.pairings = pairings;
    }

    /// Clear local drafts when their pairing disappears.
    pub fn forget_local_drafts(&mut self, space: &str) {
        let composer = &mut self.composer;
        if let Some(key) = composer.disk.pairings.remove(space)
            && composer.disk.texts.remove(&key).is_some()
        {
            composer.disk.dirty = true;
        }
        composer
            .drafts
            .retain(|destination, _| destination.space() != space);
        if composer
            .held
            .as_ref()
            .is_some_and(|(send, _)| send.destination.space() == space)
        {
            composer.held = None;
        }
        composer
            .sending
            .retain(|send| send.destination.space() != space);
    }

    fn disk_key(&self, destination: &Destination) -> Option<(String, String)> {
        let pairing = self.composer.disk.pairing(destination)?;
        let conversation = match destination {
            Destination::Lead(space, project) => {
                let id = self
                    .space(space)?
                    .projects
                    .iter()
                    .find(|item| item.name == *project)?
                    .id;
                format!("lead:{id}")
            }
            Destination::Task(_, id) => format!("task:{id}"),
        };
        Some((pairing.clone(), conversation))
    }

    /// Restore the active conversation without restoring picks, replies, images, or a send.
    pub fn restore_local_draft(&mut self, destination: &Destination) {
        if self
            .composer
            .drafts
            .get(destination)
            .is_some_and(|draft| draft.restored)
        {
            return;
        }
        let Some((scope, conversation)) = self.disk_key(destination) else {
            return;
        };
        let persisted = self
            .composer
            .disk
            .texts
            .get(&scope)
            .and_then(|drafts| drafts.get(&conversation));
        let draft = self.composer.drafts.entry(destination.clone()).or_default();
        if draft.text.is_empty()
            && draft.revision == 0
            && let Some(text) = persisted
        {
            draft.replace(text);
        }
        draft.restored = true;
    }

    fn collect_draft_edits(&mut self) -> bool {
        if self.composer.disk.path.is_none() {
            return false;
        }
        let records: Vec<_> = self
            .composer
            .drafts
            .iter()
            .filter(|(_, draft)| draft.restored || draft.revision != 0)
            .filter_map(|(destination, draft)| {
                let key = self.disk_key(destination)?;
                Some((key, draft.text.as_str()))
            })
            .collect();
        let mut changed = false;
        for (key, text) in records {
            changed |= self.composer.disk.update(key, text);
        }
        changed
    }

    /// Coalesce edits until the clock sees a quiet tick.
    pub(crate) fn tick_local_drafts(&mut self) {
        if !self.collect_draft_edits() {
            self.write_local_drafts();
        }
    }

    /// A graceful close does not wait for the debounce window.
    pub(crate) fn flush_local_drafts(&mut self) {
        self.collect_draft_edits();
        self.write_local_drafts();
    }

    fn write_local_drafts(&mut self) {
        if let Err(error) = self.composer.disk.write() {
            eprintln!("threadlane-desktop: could not save drafts: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use threadlane_client::{ClientCore, ClientDirs};
    use threadlane_core::client::ProjectSummary;
    use threadlane_core::{
        ids::{ProjectId, TaskId},
        time::Timestamp,
    };

    fn desktop(dirs: &ClientDirs, hubs: &[PairedHub]) -> AppState {
        let mut app = AppState::paired(hubs.iter().map(|hub| hub.name.as_str()));
        app.set_client_dir(dirs.root.clone());
        app.load_local_drafts(hubs);
        for hub in hubs {
            app.project_created(
                &hub.name,
                ProjectSummary {
                    id: ProjectId(7),
                    name: "api".to_owned(),
                    is_general: false,
                    paused: false,
                    mode_ceiling: None,
                    archived: false,
                    reference_links: Vec::new(),
                },
            );
        }
        app
    }

    #[test]
    fn restart_restores_separate_text_and_does_not_reuse_a_replaced_pairing() {
        let tmp = tempfile::tempdir().unwrap();
        let dirs = ClientDirs::new(tmp.path());
        let mut core = ClientCore::load(dirs.clone()).unwrap();
        let work_socket = tmp.path().join("work.sock");
        core.pair("work", work_socket.clone()).unwrap();
        core.pair("home", tmp.path().join("home.sock")).unwrap();

        let work = Destination::Lead("work".into(), "api".into());
        let home = Destination::Lead("home".into(), "api".into());
        let task = Destination::Task("work".into(), TaskId(7));
        let mut app = desktop(&dirs, core.hubs());
        app.edit_draft(&work, "@Reviewer work draft");
        app.pick_agent(&work, "Reviewer", 0);
        app.edit_draft(&home, "home draft");
        app.edit_draft(&task, "task draft");
        app.tick_local_drafts();
        assert!(!tmp.path().join(FILE).exists());
        app.tick_local_drafts();
        assert!(tmp.path().join(FILE).exists());
        drop(app);

        core = ClientCore::load(dirs.clone()).unwrap();
        let mut reopened = desktop(&dirs, core.hubs());
        for destination in [&work, &home, &task] {
            reopened.restore_local_draft(destination);
            assert!(!reopened.is_sending(destination));
            assert!(reopened.picked_agents(destination).is_empty());
        }
        assert_eq!(reopened.draft(&work), "@Reviewer work draft");
        assert_eq!(reopened.draft(&home), "home draft");
        assert_eq!(reopened.draft(&task), "task draft");

        reopened.edit_draft(&home, "");
        reopened.flush_local_drafts();
        core.unpair("work").unwrap();
        core.pair("work", work_socket).unwrap();
        let mut replaced = desktop(&dirs, core.hubs());
        for destination in [&work, &home, &task] {
            replaced.restore_local_draft(destination);
            assert!(replaced.draft(destination).is_empty());
        }
    }

    #[test]
    fn confirming_an_older_send_does_not_erase_a_new_edit_with_the_same_text() {
        let tmp = tempfile::tempdir().unwrap();
        let dirs = ClientDirs::new(tmp.path());
        let mut core = ClientCore::load(dirs.clone()).unwrap();
        core.pair("work", tmp.path().join("work.sock")).unwrap();
        let work = Destination::Lead("work".into(), "api".into());
        let mut app = desktop(&dirs, core.hubs());
        app.edit_draft(&work, "first");
        let at = Timestamp::from_millis(0);
        let hold = app.request_send(work.clone(), at).held.unwrap();
        let send = (0..super::super::SEND_HOLD_SECONDS)
            .find_map(|_| app.tick_send(hold))
            .unwrap();
        app.edit_draft(&work, "newer");
        app.edit_draft(&work, "first");
        app.finish_send(
            send,
            Ok(threadlane_client::Sent {
                space: "work".into(),
                project: Some("api".into()),
                client_message_id: "test-message".into(),
                accepted: threadlane_core::client::Accepted {
                    event_id: threadlane_core::ids::EventId(1),
                    project_id: ProjectId(7),
                    duplicate: false,
                },
            }),
        );
        app.flush_local_drafts();
        let mut reopened = desktop(&dirs, core.hubs());
        reopened.restore_local_draft(&work);
        assert_eq!(reopened.draft(&work), "first");
    }
}
