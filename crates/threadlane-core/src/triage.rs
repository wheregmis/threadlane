//! The cheap triage model for lead wakes: before a full lead run, the hub can
//! ask a cheap model whether the wake needs the lead at all. It answers only
//! "stay silent" (recorded with its reason) or "escalate" (the lead runs as
//! before). It never acts and never messages you. Off unless a model is named
//! for the kind of wake.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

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

/// Which cheap model triages each kind of lead wake. A kind with no model is
/// not triaged: the lead wakes as before. Empty means off.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Triage {
    /// The model by wake kind (see [`TRIAGE_EVENT_TYPES`]).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub models: BTreeMap<String, String>,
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
}

/// A project's triage setting as a client reads it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriageSetting {
    /// The project's own setting; `None` follows the hub's.
    pub project: Option<Triage>,
    /// The hub's default from its configuration file.
    pub hub: Triage,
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

/// `triage` with its model names trimmed and blank ones dropped, or why it
/// cannot be stored.
///
/// # Errors
///
/// What to tell the user: a wake kind that cannot be triaged, or a model name
/// that is too long or spans lines.
pub fn check_triage(triage: &Triage) -> Result<Triage, String> {
    let mut models = BTreeMap::new();
    for (kind, model) in &triage.models {
        if !TRIAGE_EVENT_TYPES.iter().any(|(known, _)| known == kind) {
            let known: Vec<_> = TRIAGE_EVENT_TYPES.iter().map(|(kind, _)| *kind).collect();
            return Err(format!(
                "{kind:?} wakes cannot be triaged; choose from {}.",
                known.join(", ")
            ));
        }
        if let Some(model) = check_triage_model(model)? {
            models.insert(kind.clone(), model);
        }
    }
    Ok(Triage { models })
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
        }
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
        };
        assert_eq!(setting.effective(), &hub);
        setting.project = Some(Triage::default());
        assert!(
            setting.effective().is_off(),
            "an empty project setting is off"
        );
    }
}
