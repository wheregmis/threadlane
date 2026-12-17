//! A project's lead wake triage in Setup → Team: which cheap model, if
//! any, decides whether each kind of wake needs the lead.

use threadlane_core::triage::{TRIAGE_EVENT_TYPES, Triage, TriageSetting};

use crate::{Activity, AppState, describe};

/// What Team shows of a project's triage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TriageView {
    /// One line per kind of wake: its name and its model, or "Off".
    pub rows: Vec<(&'static str, String)>,
    /// Where the setting comes from.
    pub source: &'static str,
    /// Whether the project has its own setting (so it can follow the hub's).
    pub own: bool,
}

/// The models a setting names, one per kind of wake, blank for off.
fn values(triage: &Triage) -> [String; 4] {
    TRIAGE_EVENT_TYPES.map(|(kind, _)| triage.model(kind).unwrap_or_default().to_owned())
}

/// The setting the form's fields describe: one model per kind, blank ones off.
#[must_use]
pub fn parse_triage(fields: [&str; 4]) -> Triage {
    Triage {
        models: TRIAGE_EVENT_TYPES
            .iter()
            .zip(fields)
            .filter(|(_, model)| !model.trim().is_empty())
            .map(|((kind, _), model)| ((*kind).to_owned(), model.trim().to_owned()))
            .collect(),
    }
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
                        .model(kind)
                        .map_or_else(|| "Off".to_owned(), str::to_owned),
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

    /// Opens the editor and returns the models to prefill it with.
    pub fn edit_triage(&mut self, space: &str, project: &str) -> Option<[String; 4]> {
        if !self.can_edit_triage() {
            return None;
        }
        let key = (space.to_owned(), project.to_owned());
        let Some(Ok(setting)) = self.triage.get(&key) else {
            return None;
        };
        let values = values(setting.effective());
        self.triage_edit = Some(key);
        Some(values)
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
                Some(parse_triage(fields))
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

    fn hub_routines() -> TriageSetting {
        TriageSetting {
            project: None,
            hub: parse_triage(["haiku", "", "", ""]),
        }
    }

    #[test]
    fn team_says_where_the_setting_comes_from() {
        let off = triage_view(&TriageSetting::default());
        assert!(off.rows.iter().all(|(_, model)| model == "Off"));
        assert!(off.source.starts_with("Off"), "{}", off.source);
        assert!(!off.own);

        let hub = triage_view(&hub_routines());
        assert_eq!(hub.rows[0], ("Routines", "haiku".to_owned()));
        assert!(hub.source.contains("hub's configuration"));

        let own = triage_view(&TriageSetting {
            project: Some(Triage::default()),
            ..hub_routines()
        });
        assert!(own.own && own.rows.iter().all(|(_, model)| model == "Off"));
    }

    #[test]
    fn blank_fields_are_off_and_names_are_trimmed() {
        let triage = parse_triage([" haiku ", "", "  ", "mini"]);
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

        let sent = state
            .submit_triage("work", "api", Some(["haiku", "", "haiku", ""]))
            .unwrap();
        assert_eq!(sent, Some(parse_triage(["haiku", "", "haiku", ""])));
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
