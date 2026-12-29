//! Lead wake triage: which cheap model, if any, decides whether each kind
//! of wake needs the lead, and on which of the hub's backends it runs. A
//! project sets it in Setup → Team; the space sets the default its
//! projects follow on its Team page ("Team, routines, usage"). A project's
//! own setting wins, then the space's, then the hub's configuration.

use threadlane_core::backend::split_effort;
use threadlane_core::model::BackendKind;
use threadlane_core::triage::{TRIAGE_EVENT_TYPES, Triage, TriageLevel, TriageSetting};

use crate::{Activity, AppState, Models, describe};

/// What Team shows of a project's or the space's triage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TriageView {
    /// One line per kind of wake: its name and its model, or "Off".
    pub rows: Vec<(&'static str, String)>,
    /// Which level the shown setting comes from.
    pub level: TriageLevel,
    /// Where the setting comes from, in words.
    pub source: &'static str,
    /// Whether this level has its own setting, so it can follow the one
    /// above it again.
    pub own: bool,
    /// What the button that drops its own setting says: the level it would
    /// follow.
    pub follow: &'static str,
    /// The backends the editor offers besides Any backend; `None` when the
    /// hub predates choosing one.
    pub backends: Option<Vec<BackendKind>>,
}

/// The models a setting names, one per kind of wake, blank for off.
fn values(triage: &Triage) -> [String; 4] {
    TRIAGE_EVENT_TYPES.map(|(kind, _)| triage.model(kind).unwrap_or_default().to_owned())
}

/// The setting the form's fields describe: one model per kind, blank ones
/// off, each on its backend (`None`: any).
#[must_use]
pub fn parse_triage(fields: [&str; 4], backends: [Option<BackendKind>; 4]) -> Triage {
    let mut triage = Triage::default();
    for (((kind, _), model), backend) in TRIAGE_EVENT_TYPES.iter().zip(fields).zip(backends) {
        triage.set(kind, backend, model);
    }
    triage
}

/// The other backend whose synced models list `model` when `backend`'s do
/// not, so the pair cannot be meant. `None` when they fit, or when nothing
/// is known about either.
#[must_use]
pub fn model_belongs_elsewhere(
    models: Option<&Models>,
    backend: BackendKind,
    model: &str,
) -> Option<BackendKind> {
    let models = models?;
    let (model, _) = split_effort(model.trim());
    let lists = |kind: &BackendKind| {
        models
            .get(kind)
            .is_some_and(|listed| listed.iter().any(|known| known.id == model))
    };
    if model.is_empty() || lists(&backend) {
        return None;
    }
    models
        .keys()
        .find(|kind| **kind != backend && lists(kind))
        .copied()
}

/// Why the form's draft cannot be saved, in words for the owner.
///
/// # Errors
///
/// A backend the hub predates or cannot run now, or a model another
/// backend lists and the chosen one does not.
pub fn check_triage_draft(
    triage: &Triage,
    available: Option<&[BackendKind]>,
    models: Option<&Models>,
) -> Result<(), String> {
    for (kind, backend) in &triage.backends {
        let label = threadlane_core::triage::kind_label(kind);
        let Some(available) = available else {
            return Err(format!(
                "{label}: this hub predates choosing a triage backend; choose Any backend or update the hub."
            ));
        };
        if !available.contains(backend) {
            let offered: Vec<_> = available.iter().map(|kind| kind.as_str()).collect();
            let offered = if offered.is_empty() {
                "choose Any backend".to_owned()
            } else {
                format!("choose {} or Any backend", offered.join(", "))
            };
            return Err(format!(
                "{label}: {backend} cannot run on the hub machine now; {offered}."
            ));
        }
        let model = triage.model(kind).unwrap_or_default();
        if let Some(owner) = model_belongs_elsewhere(models, *backend, model) {
            return Err(format!(
                "{label}: {model} is a {owner} model, and {backend} does not list it. Choose a {backend} model or the {owner} backend."
            ));
        }
    }
    Ok(())
}

/// How Team describes `setting`: a project's when `for_project`, else
/// the space's default (read with no project setting).
#[must_use]
pub fn triage_view(setting: &TriageSetting, for_project: bool) -> TriageView {
    let effective = setting.effective();
    let level = setting.level();
    let off = effective.is_off();
    let source = match (for_project, level, off) {
        (_, TriageLevel::Project, _) => "Set for this project.",
        (true, TriageLevel::Space, false) => "From the space's default (Team, routines, usage).",
        (true, TriageLevel::Space, true) => {
            "Off by the space's default (Team, routines, usage): wakes reach the lead untriaged, except routines given their own model."
        }
        (false, TriageLevel::Space, false) => {
            "Set for this space: every project without its own setting follows it."
        }
        (false, TriageLevel::Space, true) => {
            "Off for this space: projects without their own setting wake their lead untriaged, except routines given their own model."
        }
        (_, TriageLevel::Hub, true) => {
            "Off: wakes reach the lead untriaged, except routines given their own model. Neither the space nor the hub's configuration sets a triage model."
        }
        (_, TriageLevel::Hub, false) => {
            "From the hub's configuration ([triage] in space.toml); the space sets no default."
        }
    };
    let own = if for_project {
        setting.project.is_some()
    } else {
        setting.space.is_some()
    };
    let follow = if for_project && setting.space.is_some() {
        "Follow space default"
    } else {
        "Follow hub setting"
    };
    TriageView {
        rows: TRIAGE_EVENT_TYPES
            .iter()
            .map(|(kind, label)| {
                (
                    *label,
                    effective
                        .choice(kind)
                        .map_or_else(|| "Off".to_owned(), |choice| choice.to_string()),
                )
            })
            .collect(),
        level,
        source,
        own,
        follow,
        backends: setting.backends.clone(),
    }
}

/// Which triage a Team editor shows: a project's (`Some`), or the space's
/// default (`None`).
fn key(space: &str, project: Option<&str>) -> crate::InSpace<Option<String>> {
    (space.to_owned(), project.map(str::to_owned))
}

impl AppState {
    /// Takes the triage setting one hub reported for a project, or with no
    /// project for the space's default.
    pub fn apply_triage(
        &mut self,
        space: String,
        project: Option<String>,
        setting: Result<TriageSetting, threadlane_client::ClientError>,
    ) {
        self.triage
            .insert((space, project), setting.map_err(|error| describe(&error)));
    }

    /// Marks the start of a read of a project's (or the space's) triage:
    /// pass what this returns to [`Self::apply_triage_read`]. A save of the
    /// setting, or of the space's default it follows, finishing before the
    /// read's answer makes that answer stale.
    #[must_use]
    pub fn triage_read(&self, space: &str, project: Option<&str>) -> u64 {
        let saves = |key| self.triage_saves.get(&key).copied().unwrap_or(0);
        let default = saves(key(space, None));
        match project {
            Some(_) => default + saves(key(space, project)),
            None => default,
        }
    }

    /// Takes the answer of a read started at `read`, unless a save has
    /// finished since. While the setting's editor is open, a failed read
    /// keeps the last setting read, so the draft stays open and can be
    /// cancelled, and reports the failure instead.
    pub fn apply_triage_read(
        &mut self,
        space: String,
        project: Option<String>,
        read: u64,
        setting: Result<TriageSetting, threadlane_client::ClientError>,
    ) {
        if read != self.triage_read(&space, project.as_deref()) {
            return;
        }
        let at = (space, project);
        if let Err(error) = &setting
            && self.triage_edit.as_ref() == Some(&at)
            && matches!(self.triage.get(&at), Some(Ok(_)))
        {
            self.report(Activity::Failed(format!(
                "Could not refresh lead wake triage: {}",
                describe(error)
            )));
            return;
        }
        self.apply_triage(at.0, at.1, setting);
    }

    /// The project's (or with `None` the space's) triage as Team shows it,
    /// or why it cannot be shown.
    pub fn triage_view(&self, space: &str, project: Option<&str>) -> Result<TriageView, &str> {
        match self.triage.get(&key(space, project)) {
            Some(Ok(setting)) => Ok(triage_view(setting, project.is_some())),
            Some(Err(why)) => Err(why),
            None => Err("Loading lead wake triage…"),
        }
    }

    /// Whether the triage editor can be opened without replacing a draft.
    #[must_use]
    pub fn can_edit_triage(&self) -> bool {
        self.triage_edit.is_none() && !self.triage_saving
    }

    /// Opens the editor, with the backends drafted from the setting, and
    /// returns the models to prefill it with.
    pub fn edit_triage(&mut self, space: &str, project: Option<&str>) -> Option<[String; 4]> {
        if !self.can_edit_triage() {
            return None;
        }
        let key = key(space, project);
        let Some(Ok(setting)) = self.triage.get(&key) else {
            return None;
        };
        let effective = setting.effective();
        let values = values(effective);
        self.triage_backends = TRIAGE_EVENT_TYPES.map(|(kind, _)| effective.backend(kind));
        self.triage_edit = Some(key);
        Some(values)
    }

    /// The open editor's backend for each kind of wake (`None`: any).
    #[must_use]
    pub fn triage_backends(&self) -> [Option<BackendKind>; 4] {
        self.triage_backends
    }

    /// Chooses the backend of one row of the open editor.
    pub fn pick_triage_backend(&mut self, row: usize, backend: Option<BackendKind>) {
        if self.triage_edit.is_some()
            && !self.triage_saving
            && let Some(slot) = self.triage_backends.get_mut(row)
        {
            *slot = backend;
        }
    }

    /// Whether this project's (or the space's) editor is open, and whether
    /// a save is under way.
    #[must_use]
    pub fn triage_editor(&self, space: &str, project: Option<&str>) -> Option<bool> {
        self.triage_edit
            .as_ref()
            .is_some_and(|(at, named)| at == space && named.as_deref() == project)
            .then_some(self.triage_saving)
    }

    /// Closes the editor without saving.
    pub fn keep_triage(&mut self) {
        if !self.triage_saving {
            self.triage_edit = None;
        }
    }

    /// Marks a save of the open editor, or of following the level above
    /// (`fields` `None`), as under way, and returns what to send.
    pub fn submit_triage(
        &mut self,
        space: &str,
        project: Option<&str>,
        fields: Option<[&str; 4]>,
    ) -> Option<Option<Triage>> {
        if self.triage_saving {
            return None;
        }
        let triage = match fields {
            Some(fields) => {
                if self.triage_editor(space, project) != Some(false) {
                    return None;
                }
                let triage = parse_triage(fields, self.triage_backends);
                let available = match self.triage.get(&key(space, project)) {
                    Some(Ok(setting)) => setting.backends.as_deref(),
                    _ => None,
                };
                if let Err(why) = check_triage_draft(&triage, available, self.models(space)) {
                    self.report(Activity::Failed(why));
                    return None;
                }
                Some(triage)
            }
            None => None,
        };
        self.triage_saving = true;
        Some(triage)
    }

    /// Applies a finished save; a refused one leaves the draft open. A
    /// saved space default is what its projects follow now, so their
    /// settings are dropped to be read again. Reads started before the
    /// save are dropped when they answer, so the save wins.
    pub fn finish_triage(
        &mut self,
        space: &str,
        project: Option<&str>,
        result: Result<TriageSetting, threadlane_client::ClientError>,
    ) {
        self.triage_saving = false;
        *self.triage_saves.entry(key(space, project)).or_default() += 1;
        match result {
            Ok(setting) => {
                if project.is_none() {
                    self.triage
                        .retain(|(at, named), _| at != space || named.is_none());
                }
                self.apply_triage(space.to_owned(), project.map(str::to_owned), Ok(setting));
                self.keep_triage();
                self.report(Activity::Done(match project {
                    Some(project) => format!("Saved lead wake triage for {project}."),
                    None => format!("Saved the lead wake triage default for {space}."),
                }));
            }
            Err(error) => self.report(Activity::Failed(describe(&error))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANY: [Option<BackendKind>; 4] = [None; 4];

    fn hub_routines() -> TriageSetting {
        TriageSetting {
            project: None,
            space: None,
            hub: parse_triage(["haiku", "", "", ""], ANY),
            backends: Some(vec![BackendKind::Claude, BackendKind::Codex]),
        }
    }

    fn catalog() -> Models {
        let choice = |id: &str| threadlane_core::backend::ModelChoice {
            id: id.into(),
            name: id.into(),
            efforts: Vec::new(),
        };
        Models::from([
            (BackendKind::Claude, vec![choice("claude-haiku-5-5")]),
            (BackendKind::Codex, vec![choice("gpt-5-mini")]),
        ])
    }

    #[test]
    fn team_says_where_the_setting_comes_from() {
        let off = triage_view(&TriageSetting::default(), true);
        assert!(off.rows.iter().all(|(_, model)| model == "Off"));
        assert!(off.source.starts_with("Off"), "{}", off.source);
        assert!(!off.own);

        let hub = triage_view(&hub_routines(), true);
        assert_eq!(hub.rows[0], ("Routines", "any backend · haiku".to_owned()));
        assert!(hub.source.contains("hub's configuration"));

        let own = triage_view(
            &TriageSetting {
                project: Some(Triage::default()),
                ..hub_routines()
            },
            true,
        );
        assert!(own.own && own.rows.iter().all(|(_, model)| model == "Off"));
    }

    #[test]
    fn rows_show_the_chosen_backend() {
        let mut setting = hub_routines();
        setting.project = Some(parse_triage(
            ["", "gpt-5-mini", "", ""],
            [
                Some(BackendKind::Claude),
                Some(BackendKind::Codex),
                None,
                None,
            ],
        ));
        let view = triage_view(&setting, true);
        assert_eq!(view.rows[0].1, "Off", "a backend with no model is off");
        assert_eq!(
            view.rows[1],
            ("Lead follow-ups", "codex · gpt-5-mini".to_owned())
        );
        assert_eq!(view.backends, setting.backends);
    }

    #[test]
    fn a_model_another_backend_lists_is_refused_for_the_chosen_one() {
        let models = catalog();
        let available = [BackendKind::Claude, BackendKind::Codex];
        let ok = parse_triage(
            ["claude-haiku-5-5", "custom-id", "gpt-5-mini#low", "haiku"],
            [
                Some(BackendKind::Claude),
                Some(BackendKind::Codex),
                Some(BackendKind::Codex),
                None,
            ],
        );
        assert_eq!(
            check_triage_draft(&ok, Some(&available), Some(&models)),
            Ok(())
        );

        let wrong = parse_triage(
            ["claude-haiku-5-5", "", "", ""],
            [Some(BackendKind::Codex), None, None, None],
        );
        assert_eq!(
            check_triage_draft(&wrong, Some(&available), Some(&models)).unwrap_err(),
            "Routines: claude-haiku-5-5 is a claude model, and codex does not list it. \
             Choose a codex model or the claude backend."
        );
        assert_eq!(
            check_triage_draft(&wrong, Some(&available), None),
            Ok(()),
            "unknown models: free text"
        );
        assert!(
            check_triage_draft(&wrong, Some(&[BackendKind::Claude]), None)
                .unwrap_err()
                .contains("codex cannot run on the hub machine now; choose claude or Any backend")
        );
        assert!(
            check_triage_draft(&wrong, None, None)
                .unwrap_err()
                .contains("predates choosing a triage backend")
        );
        let any = parse_triage(["haiku", "", "", ""], ANY);
        assert_eq!(check_triage_draft(&any, None, None), Ok(()), "an old hub");
    }

    #[test]
    fn blank_fields_are_off_and_names_are_trimmed() {
        let triage = parse_triage([" haiku ", "", "  ", "mini"], ANY);
        assert_eq!(triage.model("routine"), Some("haiku"));
        assert_eq!(triage.model("follow_up"), None);
        assert_eq!(triage.model("github"), None);
        assert_eq!(triage.model("outside_event"), Some("mini"));
    }

    #[test]
    fn an_edit_is_prefilled_saved_once_and_closed_when_saved() {
        let mut state = AppState::default();
        assert!(state.triage_view("work", Some("api")).is_err(), "loading");
        assert!(state.edit_triage("work", Some("api")).is_none());
        state.apply_triage("work".into(), Some("api".into()), Ok(hub_routines()));
        assert_eq!(
            state.edit_triage("work", Some("api")).unwrap(),
            ["haiku", "", "", ""].map(str::to_owned)
        );
        assert!(!state.can_edit_triage(), "one draft at a time");
        assert_eq!(state.triage_editor("work", Some("api")), Some(false));
        assert_eq!(state.triage_editor("work", Some("web")), None);

        assert_eq!(state.triage_backends(), ANY, "the hub's setting names none");
        state.models_synced("work", (catalog(), Vec::new()));
        state.pick_triage_backend(0, Some(BackendKind::Codex));
        assert!(
            state
                .submit_triage("work", Some("api"), Some(["claude-haiku-5-5", "", "", ""]))
                .is_none(),
            "a claude model on codex is refused"
        );
        assert_eq!(
            state.triage_editor("work", Some("api")),
            Some(false),
            "the draft stays open"
        );
        state.pick_triage_backend(0, None);
        state.pick_triage_backend(2, Some(BackendKind::Codex));
        let sent = state
            .submit_triage("work", Some("api"), Some(["haiku", "", "gpt-5-mini", ""]))
            .unwrap();
        let backends = [None, None, Some(BackendKind::Codex), None];
        assert_eq!(
            sent,
            Some(parse_triage(["haiku", "", "gpt-5-mini", ""], backends))
        );
        assert_eq!(state.triage_editor("work", Some("api")), Some(true));
        assert!(
            state
                .submit_triage("work", Some("api"), Some(["", "", "", ""]))
                .is_none(),
            "no second save while one is under way"
        );
        let saved = TriageSetting {
            project: sent,
            ..hub_routines()
        };
        state.finish_triage("work", Some("api"), Ok(saved));
        assert_eq!(state.triage_editor("work", Some("api")), None);
        assert!(state.triage_view("work", Some("api")).unwrap().own);

        // Following the hub again needs no open editor.
        assert_eq!(state.submit_triage("work", Some("api"), None), Some(None));
    }

    #[test]
    fn a_project_says_which_level_its_triage_comes_from() {
        let space = TriageSetting {
            space: Some(parse_triage(["", "", "gpt-5-mini", ""], ANY)),
            ..hub_routines()
        };
        let follows = triage_view(&space, true);
        assert_eq!(follows.level, TriageLevel::Space);
        assert_eq!(
            follows.rows[0].1, "Off",
            "the space's default replaces the hub's"
        );
        assert_eq!(follows.rows[2].1, "any backend · gpt-5-mini");
        assert!(
            follows.source.contains("space's default"),
            "{}",
            follows.source
        );
        assert!(!follows.own);

        let own = triage_view(
            &TriageSetting {
                project: Some(parse_triage(["mini", "", "", ""], ANY)),
                ..space.clone()
            },
            true,
        );
        assert_eq!((own.level, own.own), (TriageLevel::Project, true));
        assert_eq!(own.follow, "Follow space default");

        let only_hub = triage_view(
            &TriageSetting {
                project: Some(Triage::default()),
                ..hub_routines()
            },
            true,
        );
        assert_eq!(only_hub.follow, "Follow hub setting");

        let off = triage_view(
            &TriageSetting {
                space: Some(Triage::default()),
                ..hub_routines()
            },
            true,
        );
        assert!(off.rows.iter().all(|(_, model)| model == "Off"));
        assert!(
            off.source.starts_with("Off by the space's default"),
            "{}",
            off.source
        );
    }

    #[test]
    fn the_space_page_shows_and_follows_the_hub() {
        let hub = triage_view(&hub_routines(), false);
        assert_eq!(hub.level, TriageLevel::Hub);
        assert!(!hub.own);
        assert!(hub.source.contains("hub's configuration"), "{}", hub.source);

        let set = triage_view(
            &TriageSetting {
                space: Some(parse_triage(["mini", "", "", ""], ANY)),
                ..hub_routines()
            },
            false,
        );
        assert_eq!((set.level, set.own), (TriageLevel::Space, true));
        assert_eq!(set.follow, "Follow hub setting");
        assert!(
            set.source.starts_with("Set for this space"),
            "{}",
            set.source
        );
    }

    #[test]
    fn the_space_default_has_its_own_editor_and_saving_it_reloads_projects() {
        let mut state = AppState::default();
        state.apply_triage("work".into(), None, Ok(hub_routines()));
        state.apply_triage("work".into(), Some("api".into()), Ok(hub_routines()));
        state.apply_triage("home".into(), Some("notes".into()), Ok(hub_routines()));
        assert!(!state.triage_view("work", None).unwrap().own);

        assert_eq!(
            state.edit_triage("work", None).unwrap(),
            ["haiku", "", "", ""].map(str::to_owned)
        );
        assert_eq!(state.triage_editor("work", None), Some(false));
        assert_eq!(
            state.triage_editor("work", Some("api")),
            None,
            "a project's editor is apart"
        );
        assert!(
            state
                .submit_triage("work", Some("api"), Some(["x", "", "", ""]))
                .is_none(),
            "only the open editor saves"
        );
        let sent = state
            .submit_triage("work", None, Some(["", "mini", "", ""]))
            .unwrap();
        assert_eq!(sent, Some(parse_triage(["", "mini", "", ""], ANY)));
        state.finish_triage(
            "work",
            None,
            Ok(TriageSetting {
                space: sent,
                ..hub_routines()
            }),
        );
        assert_eq!(state.triage_editor("work", None), None);
        let view = state.triage_view("work", None).unwrap();
        assert_eq!((view.level, view.own), (TriageLevel::Space, true));
        assert_eq!(
            state.triage_view("work", Some("api")),
            Err("Loading lead wake triage…"),
            "the space's projects read it again"
        );
        assert!(
            state.triage_view("home", Some("notes")).is_ok(),
            "another space's projects are untouched"
        );

        // Following the hub again needs no open editor.
        assert_eq!(state.submit_triage("work", None, None), Some(None));
    }

    fn offline() -> threadlane_client::ClientError {
        threadlane_client::ClientError::Unreachable {
            space: "work".into(),
            reason: "offline".into(),
        }
    }

    #[test]
    fn a_failed_refresh_keeps_an_open_draft_and_its_setting() {
        let mut state = AppState::default();
        state.apply_triage("work".into(), None, Ok(hub_routines()));
        state.edit_triage("work", None).unwrap();
        let read = state.triage_read("work", None);
        state.apply_triage_read("work".into(), None, read, Err(offline()));
        assert!(state.triage_view("work", None).is_ok(), "still shown");
        assert_eq!(state.triage_editor("work", None), Some(false));
        state.keep_triage();
        assert_eq!(state.triage_editor("work", None), None, "cancellable");

        // With no editor open, the failure shows in place of the setting.
        state.apply_triage_read("work".into(), None, read, Err(offline()));
        assert!(state.triage_view("work", None).is_err());
    }

    #[test]
    fn a_read_started_before_a_space_save_is_dropped() {
        let mut state = AppState::default();
        state.apply_triage("work".into(), None, Ok(hub_routines()));
        state.apply_triage("work".into(), Some("api".into()), Ok(hub_routines()));
        let stale_project = state.triage_read("work", Some("api"));
        let stale_space = state.triage_read("work", None);
        state.edit_triage("work", None).unwrap();
        let sent = state
            .submit_triage("work", None, Some(["mini", "", "", ""]))
            .unwrap();
        let saved = TriageSetting {
            space: sent,
            ..hub_routines()
        };
        state.finish_triage("work", None, Ok(saved.clone()));

        state.apply_triage_read(
            "work".into(),
            Some("api".into()),
            stale_project,
            Ok(hub_routines()),
        );
        assert_eq!(
            state.triage_view("work", Some("api")),
            Err("Loading lead wake triage…"),
            "the project's stale read is dropped"
        );
        state.apply_triage_read("work".into(), None, stale_space, Ok(hub_routines()));
        assert_eq!(
            state.triage_view("work", None).unwrap().level,
            TriageLevel::Space,
            "the save wins over the space's stale read"
        );

        let fresh = state.triage_read("work", Some("api"));
        state.apply_triage_read("work".into(), Some("api".into()), fresh, Ok(saved));
        assert_eq!(
            state.triage_view("work", Some("api")).unwrap().level,
            TriageLevel::Space
        );
    }

    #[test]
    fn removing_a_space_closes_only_its_triage_editor() {
        let mut state = AppState::default();
        state.apply_triage("work".into(), None, Ok(hub_routines()));
        state.apply_triage("home".into(), None, Ok(hub_routines()));
        state.edit_triage("home", None).unwrap();
        state.space_removed("work");
        assert_eq!(state.triage_editor("home", None), Some(false), "kept");
        assert!(state.triage_view("work", None).is_err(), "forgotten");
        state.space_removed("home");
        assert_eq!(state.triage_editor("home", None), None);
        assert!(state.can_edit_triage());
    }
}
