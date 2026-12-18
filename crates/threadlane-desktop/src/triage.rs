//! A project's lead wake triage in Setup → Team: which cheap model, if
//! any, decides whether each kind of wake needs the lead, and on which of
//! the hub's backends it runs.

use threadlane_core::backend::split_effort;
use threadlane_core::model::BackendKind;
use threadlane_core::triage::{TRIAGE_EVENT_TYPES, Triage, TriageSetting};

use crate::{Activity, AppState, Models, describe};

/// What Team shows of a project's triage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TriageView {
    /// One line per kind of wake: its name and its model, or "Off".
    pub rows: Vec<(&'static str, String)>,
    /// Where the setting comes from.
    pub source: &'static str,
    /// Whether the project has its own setting (so it can follow the hub's).
    pub own: bool,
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

/// How Team describes `setting`.
#[must_use]
pub fn triage_view(setting: &TriageSetting) -> TriageView {
    let effective = setting.effective();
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
        source: match (&setting.project, effective.is_off()) {
            (Some(_), _) => "Set for this project.",
            (None, true) => {
                "Off: wakes reach the lead untriaged, except routines given their own model. The hub's configuration sets no triage model."
            }
            (None, false) => "From the hub's configuration ([triage] in space.toml).",
        },
        own: setting.project.is_some(),
        backends: setting.backends.clone(),
    }
}

impl AppState {
    /// Takes the triage setting one hub reported for a project.
    pub fn apply_triage(
        &mut self,
        space: String,
        project: String,
        setting: Result<TriageSetting, threadlane_client::ClientError>,
    ) {
        self.triage
            .insert((space, project), setting.map_err(|error| describe(&error)));
    }

    /// The project's triage as Team shows it, or why it cannot be shown.
    pub fn triage_view(&self, space: &str, project: &str) -> Result<TriageView, &str> {
        match self.triage.get(&(space.to_owned(), project.to_owned())) {
            Some(Ok(setting)) => Ok(triage_view(setting)),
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
    pub fn edit_triage(&mut self, space: &str, project: &str) -> Option<[String; 4]> {
        if !self.can_edit_triage() {
            return None;
        }
        let key = (space.to_owned(), project.to_owned());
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

    /// Whether this project's editor is open, and whether a save is under way.
    #[must_use]
    pub fn triage_editor(&self, space: &str, project: &str) -> Option<bool> {
        self.triage_edit
            .as_ref()
            .is_some_and(|(at, named)| at == space && named == project)
            .then_some(self.triage_saving)
    }

    /// Closes the editor without saving.
    pub fn keep_triage(&mut self) {
        if !self.triage_saving {
            self.triage_edit = None;
        }
    }

    /// Marks a save of the open editor, or of following the hub (`fields`
    /// `None`), as under way, and returns what to send.
    pub fn submit_triage(
        &mut self,
        space: &str,
        project: &str,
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
                let available = match self.triage.get(&(space.to_owned(), project.to_owned())) {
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

    /// Applies a finished save; a refused one leaves the draft open.
    pub fn finish_triage(
        &mut self,
        space: &str,
        project: &str,
        result: Result<TriageSetting, threadlane_client::ClientError>,
    ) {
        self.triage_saving = false;
        match result {
            Ok(setting) => {
                self.apply_triage(space.to_owned(), project.to_owned(), Ok(setting));
                self.keep_triage();
                self.report(Activity::Done(format!(
                    "Saved lead wake triage for {project}."
                )));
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
        let off = triage_view(&TriageSetting::default());
        assert!(off.rows.iter().all(|(_, model)| model == "Off"));
        assert!(off.source.starts_with("Off"), "{}", off.source);
        assert!(!off.own);

        let hub = triage_view(&hub_routines());
        assert_eq!(hub.rows[0], ("Routines", "any backend · haiku".to_owned()));
        assert!(hub.source.contains("hub's configuration"));

        let own = triage_view(&TriageSetting {
            project: Some(Triage::default()),
            ..hub_routines()
        });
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
        let view = triage_view(&setting);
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
        assert!(state.triage_view("work", "api").is_err(), "loading");
        assert!(state.edit_triage("work", "api").is_none());
        state.apply_triage("work".into(), "api".into(), Ok(hub_routines()));
        assert_eq!(
            state.edit_triage("work", "api").unwrap(),
            ["haiku", "", "", ""].map(str::to_owned)
        );
        assert!(!state.can_edit_triage(), "one draft at a time");
        assert_eq!(state.triage_editor("work", "api"), Some(false));
        assert_eq!(state.triage_editor("work", "web"), None);

        assert_eq!(state.triage_backends(), ANY, "the hub's setting names none");
        state.models_synced("work", (catalog(), Vec::new()));
        state.pick_triage_backend(0, Some(BackendKind::Codex));
        assert!(
            state
                .submit_triage("work", "api", Some(["claude-haiku-5-5", "", "", ""]))
                .is_none(),
            "a claude model on codex is refused"
        );
        assert_eq!(
            state.triage_editor("work", "api"),
            Some(false),
            "the draft stays open"
        );
        state.pick_triage_backend(0, None);
        state.pick_triage_backend(2, Some(BackendKind::Codex));
        let sent = state
            .submit_triage("work", "api", Some(["haiku", "", "gpt-5-mini", ""]))
            .unwrap();
        let backends = [None, None, Some(BackendKind::Codex), None];
        assert_eq!(
            sent,
            Some(parse_triage(["haiku", "", "gpt-5-mini", ""], backends))
        );
        assert_eq!(state.triage_editor("work", "api"), Some(true));
        assert!(
            state
                .submit_triage("work", "api", Some(["", "", "", ""]))
                .is_none(),
            "no second save while one is under way"
        );
        let saved = TriageSetting {
            project: sent,
            ..hub_routines()
        };
        state.finish_triage("work", "api", Ok(saved));
        assert_eq!(state.triage_editor("work", "api"), None);
        assert!(state.triage_view("work", "api").unwrap().own);

        // Following the hub again needs no open editor.
        assert_eq!(state.submit_triage("work", "api", None), Some(None));
    }
}
