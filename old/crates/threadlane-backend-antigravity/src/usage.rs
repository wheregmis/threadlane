//! The account's model quotas, from `agy usage --json`.
//!
//! The JSON shape is not documented, so any object with a remaining
//! fraction or percentage counts as one window; anything else is ignored.

use serde_json::Value as Json;
use threadlane_core::backend::UsageWindow;
use threadlane_core::time::Timestamp;

/// The most windows shown: Antigravity has one per model family.
const MAX_WINDOWS: usize = 4;

const LABELS: [&str; 7] = [
    "display_name",
    "displayName",
    "label",
    "model",
    "name",
    "bucket_name",
    "bucketName",
];

pub(crate) fn parse(body: &[u8]) -> Vec<UsageWindow> {
    let Ok(usage) = serde_json::from_slice::<Json>(body) else {
        return Vec::new();
    };
    let mut windows = Vec::new();
    collect(&usage, "Quota", &mut windows);
    windows.dedup_by(|a, b| a.label == b.label);
    windows.truncate(MAX_WINDOWS);
    windows
}

/// A quota nested under a model takes the model's name.
fn collect(value: &Json, inherited: &str, windows: &mut Vec<UsageWindow>) {
    match value {
        Json::Array(items) => items
            .iter()
            .for_each(|item| collect(item, inherited, windows)),
        Json::Object(fields) => {
            let label = LABELS
                .iter()
                .find_map(|key| fields.get(*key)?.as_str())
                .unwrap_or(inherited);
            if let Some(used) = used_percent(value) {
                windows.push(UsageWindow::new(label, used, resets_at(value)));
            } else {
                fields
                    .values()
                    .for_each(|field| collect(field, label, windows));
            }
        }
        _ => {}
    }
}

fn used_percent(value: &Json) -> Option<f64> {
    let number = |keys: &[&str]| keys.iter().find_map(|key| value.get(*key)?.as_f64());
    number(&["remaining_fraction", "remainingFraction"])
        .map(|left| (1.0 - left) * 100.0)
        .or_else(|| {
            number(&["remaining_percentage", "remainingPercentage"]).map(|left| 100.0 - left)
        })
        .or_else(|| number(&["used_percent", "usedPercent"]))
}

fn resets_at(value: &Json) -> Option<Timestamp> {
    ["reset_time", "resetTime", "resets_at", "resetsAt"]
        .iter()
        .find_map(|key| value.get(*key))
        .and_then(|at| match at {
            Json::String(text) => text
                .parse::<jiff::Timestamp>()
                .ok()
                .map(|at| Timestamp::from_millis(at.as_millisecond())),
            // Seconds since the epoch.
            Json::Number(secs) => secs
                .as_i64()
                .map(|secs| Timestamp::from_millis(secs.saturating_mul(1000))),
            _ => None,
        })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn any_object_with_a_remaining_share_is_a_window() {
        let body = json!({"models": [
            {"display_name": "Gemini 3 Pro", "quota_info": {"remaining_fraction": 0.25, "reset_time": "2026-12-02T10:00:00Z"}},
            {"model": "claude", "remaining_percentage": 90},
            {"model": "nothing here"},
        ]})
        .to_string();
        let windows = parse(body.as_bytes());
        assert_eq!(
            windows
                .iter()
                .map(|w| (w.label.as_str(), w.used_percent))
                .collect::<Vec<_>>(),
            [("Gemini 3 Pro", 75), ("claude", 10)]
        );
        assert_eq!(
            windows[0].resets_at,
            Some(Timestamp::from_millis(1_796_205_600_000))
        );
        assert!(parse(b"Eligibility check failed").is_empty());
    }
}
