//! The cheap triage model for lead wakes: before a full lead run, the hub can
//! ask a cheap model whether the wake needs the lead at all. It answers only
//! "stay silent" (recorded with its reason) or "escalate" (the lead runs as
//! before). It never acts and never messages you. Off unless a model is named
//! for the kind of wake. Each kind may also name the backend that runs its
//! model; without one the hub machine's first free backend runs it.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::model::BackendKind;

/// The longest model name, in characters.
pub const MAX_TRIAGE_MODEL: usize = 200;

/// The start of the skip reason of events the triage model kept from the
/// lead; its own reason follows.
pub const SILENT_PREFIX: &str = "Triage model stayed silent: ";

/// A wake from an owner routine, at its scheduled time.
pub const ROUTINE: &str = "routine";
/// A wake from a follow-up the lead set for itself.
pub const FOLLOW_UP: &str = "follow_up";
/// A GitHub notification for the lead (not about a task's branch or pull
/// request, which always wakes the lead).
pub const GITHUB: &str = "github";
/// Another outside event for the lead, from a source other than GitHub.
pub const OUTSIDE: &str = "outside_event";

/// The kinds of wake that can be triaged, each with what Setup calls it.
/// Every other kind (your messages, answered decisions, task results, stops,
/// merges and approvals) always wakes the lead.
pub const TRIAGE_EVENT_TYPES: [(&str, &str); 4] = [
    (ROUTINE, "Routines"),
    (FOLLOW_UP, "Lead follow-ups"),
    (GITHUB, "GitHub notifications"),
    (OUTSIDE, "Other outside events"),
];

/// Which cheap model triages each kind of lead wake, and on which backend.
/// A kind with no model is not triaged: the lead wakes as before. Empty
/// means off.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Triage {
    /// The model by wake kind (see [`TRIAGE_EVENT_TYPES`]).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub models: BTreeMap<String, String>,
    /// The backend that runs each kind's model. A kind with a model and no
    /// backend (every setting saved before backends could be chosen) runs
    /// on the hub machine's first free backend.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub backends: BTreeMap<String, BackendKind>,
}

/// The backend and model that triage one kind of wake.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TriageChoice {
    /// `None` runs on the hub machine's first free backend.
    pub backend: Option<BackendKind>,
    pub model: String,
}

impl fmt::Display for TriageChoice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.backend {
            Some(backend) => write!(f, "{backend} · {}", self.model),
            None => write!(f, "any backend · {}", self.model),
        }
    }
}

impl Triage {
    /// Whether no kind of wake is triaged.
    #[must_use]
    pub fn is_off(&self) -> bool {
        self.models.is_empty()
    }

    /// The model for wakes of `kind`, if one is set.
    #[must_use]
    pub fn model(&self, kind: &str) -> Option<&str> {
        self.models.get(kind).map(String::as_str)
    }

    /// The backend chosen for wakes of `kind`, if one is.
    #[must_use]
    pub fn backend(&self, kind: &str) -> Option<BackendKind> {
        self.backends.get(kind).copied()
    }

    /// The backend and model that triage wakes of `kind`, if any do.
    #[must_use]
    pub fn choice(&self, kind: &str) -> Option<TriageChoice> {
        Some(TriageChoice {
            backend: self.backend(kind),
            model: self.model(kind)?.to_owned(),
        })
    }

    /// Sets `kind`'s backend and model; a blank model turns it off.
    pub fn set(&mut self, kind: &str, backend: Option<BackendKind>, model: &str) {
        self.models.remove(kind);
        self.backends.remove(kind);
        let model = model.trim();
        if model.is_empty() {
            return;
        }
        self.models.insert(kind.to_owned(), model.to_owned());
        if let Some(backend) = backend {
            self.backends.insert(kind.to_owned(), backend);
        }
    }
}

/// A project's triage setting as a client reads it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriageSetting {
    /// The project's own setting; `None` follows the hub's.
    pub project: Option<Triage>,
    /// The hub's default from its configuration file.
    pub hub: Triage,
    /// The backends the hub machine can run a triage model on, in
    /// [`BackendKind::ALL`] order; `None` from a hub that predates
    /// choosing one, which ignores a chosen backend.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backends: Option<Vec<BackendKind>>,
}

impl TriageSetting {
    /// The setting the hub applies to the project.
    #[must_use]
    pub fn effective(&self) -> &Triage {
        self.project.as_ref().unwrap_or(&self.hub)
    }
}

/// `model` with its ends trimmed, `None` when blank, or why it cannot be a
/// model name.
///
/// # Errors
///
/// What to tell the user: a name that is too long or spans lines.
pub fn check_triage_model(model: &str) -> Result<Option<String>, String> {
    let model = model.trim();
    if model.is_empty() {
        return Ok(None);
    }
    if model.chars().count() > MAX_TRIAGE_MODEL || model.chars().any(char::is_control) {
        return Err(format!(
            "A triage model name is one line of at most {MAX_TRIAGE_MODEL} characters."
        ));
    }
    Ok(Some(model.to_owned()))
}

fn check_kind(kind: &str) -> Result<(), String> {
    if TRIAGE_EVENT_TYPES.iter().any(|(known, _)| *known == kind) {
        return Ok(());
    }
    let known: Vec<_> = TRIAGE_EVENT_TYPES.iter().map(|(kind, _)| *kind).collect();
    Err(format!(
        "{kind:?} wakes cannot be triaged; choose from {}.",
        known.join(", ")
    ))
}

/// What Setup calls wakes of `kind`.
#[must_use]
pub fn kind_label(kind: &str) -> &str {
    TRIAGE_EVENT_TYPES
        .iter()
        .find(|(known, _)| *known == kind)
        .map_or(kind, |(_, label)| label)
}

/// `triage` with its model names trimmed and blank ones dropped, with the
/// backend of a kind that has no model, or why it cannot be stored.
///
/// # Errors
///
/// What to tell the user: a wake kind that cannot be triaged, or a model name
/// that is too long or spans lines.
pub fn check_triage(triage: &Triage) -> Result<Triage, String> {
    let mut checked = Triage::default();
    for kind in triage.backends.keys() {
        check_kind(kind)?;
    }
    for (kind, model) in &triage.models {
        check_kind(kind)?;
        if let Some(model) = check_triage_model(model)? {
            checked.set(kind, triage.backend(kind), &model);
        }
    }
    Ok(checked)
}

/// Refuses a backend the hub cannot run, with what it can.
///
/// # Errors
///
/// What to tell the user: the kind of wake, the backend it names, and the
/// backends this hub has.
pub fn check_triage_backends(triage: &Triage, available: &[BackendKind]) -> Result<(), String> {
    for (kind, backend) in &triage.backends {
        if !available.contains(backend) {
            let offered: Vec<_> = available.iter().map(|kind| kind.as_str()).collect();
            let offered = if offered.is_empty() {
                "it has none, so choose Any backend".to_owned()
            } else {
                format!("choose {} or Any backend", offered.join(", "))
            };
            return Err(format!(
                "{}: this hub has no {backend} backend to triage with; {offered}.",
                kind_label(kind)
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn triage(pairs: &[(&str, &str)]) -> Triage {
        Triage {
            models: pairs
                .iter()
                .map(|(kind, model)| ((*kind).to_owned(), (*model).to_owned()))
                .collect(),
            backends: BTreeMap::new(),
        }
    }

    #[test]
    fn a_setting_saved_before_backends_reads_with_none() {
        let old: Triage = serde_json::from_str(r#"{"models":{"routine":"haiku"}}"#).unwrap();
        assert_eq!(
            old.choice(ROUTINE),
            Some(TriageChoice {
                backend: None,
                model: "haiku".into()
            })
        );
        let mut new = old.clone();
        new.set(GITHUB, Some(BackendKind::Codex), " mini ");
        let json = serde_json::to_string(&new).unwrap();
        assert_eq!(
            json,
            r#"{"models":{"github":"mini","routine":"haiku"},"backends":{"github":"codex"}}"#
        );
        assert_eq!(serde_json::from_str::<Triage>(&json).unwrap(), new);
        assert_eq!(new.choice(GITHUB).unwrap().to_string(), "codex · mini");
        assert_eq!(
            new.choice(ROUTINE).unwrap().to_string(),
            "any backend · haiku"
        );
    }

    #[test]
    fn a_backend_without_a_model_is_off_and_unknown_backends_are_refused() {
        let mut chosen = triage(&[(ROUTINE, "haiku"), (GITHUB, " ")]);
        chosen.backends.insert(ROUTINE.into(), BackendKind::Claude);
        chosen.backends.insert(GITHUB.into(), BackendKind::Codex);
        let checked = check_triage(&chosen).unwrap();
        assert_eq!(checked.backend(ROUTINE), Some(BackendKind::Claude));
        assert_eq!(checked.backend(GITHUB), None, "blank model: off");
        chosen
            .backends
            .insert("user_message".into(), BackendKind::Codex);
        assert!(check_triage(&chosen).is_err());

        assert!(check_triage_backends(&checked, &[BackendKind::Claude]).is_ok());
        let error = check_triage_backends(&checked, &[BackendKind::Codex]).unwrap_err();
        assert_eq!(
            error,
            "Routines: this hub has no claude backend to triage with; choose codex or Any backend."
        );
    }

    #[test]
    fn checking_trims_names_and_drops_blank_ones() {
        let checked = check_triage(&triage(&[(ROUTINE, "  haiku "), (GITHUB, "   ")])).unwrap();
        assert_eq!(checked, triage(&[(ROUTINE, "haiku")]));
        assert!(check_triage(&Triage::default()).unwrap().is_off());
    }

    #[test]
    fn unknown_kinds_and_bad_names_are_refused() {
        let error = check_triage(&triage(&[("user_message", "haiku")])).unwrap_err();
        assert!(error.contains("cannot be triaged"), "{error}");
        assert!(check_triage(&triage(&[(ROUTINE, "a\nb")])).is_err());
        assert!(check_triage_model(&"m".repeat(MAX_TRIAGE_MODEL + 1)).is_err());
    }

    #[test]
    fn the_project_setting_replaces_the_hubs() {
        let hub = triage(&[(ROUTINE, "haiku")]);
        let mut setting = TriageSetting {
            project: None,
            hub: hub.clone(),
            backends: None,
        };
        assert_eq!(setting.effective(), &hub);
        setting.project = Some(Triage::default());
        assert!(
            setting.effective().is_off(),
            "an empty project setting is off"
        );
    }
}
