//! When an account that reached its usage limit can run again (#893).
//!
//! `codex exec --json` reports the limit as message text only, so the reset
//! comes from one of two places, in this order:
//!
//! 1. The plan's usage, read as for `/status` (see `usage.rs`), when it
//!    shows which window is used up. Its reset is an instant, so no clock or
//!    zone is involved.
//! 2. The time the message states. Codex ends it "try again at 3:45 PM."
//!    when the reset is on the same local day and "try again at Dec 14th,
//!    2026 3:45 PM." otherwise (`format_retry_timestamp` in its
//!    `protocol/src/error.rs`), both on the clock of the machine it ran on.
//!    It is read in that machine's zone, here, and sent on as an instant, so
//!    the hub's zone never matters.
//!
//! Anything less certain is no reset at all, and the hub's fallback
//! cooldown applies as before. So is a reset further away than
//! [`FURTHEST`]: nothing the hub applies can be cleared early, and a wrong
//! unit or date must not park Codex on a machine for longer than any plan
//! window lasts.

use std::path::Path;
use std::time::Duration;

use jiff::civil::{Date, DateTime, Time};
use jiff::tz::{AmbiguousOffset, TimeZone};
use threadlane_core::time::{Clock, Timestamp};

use crate::usage;

/// The furthest a reset can be and still be believed: the longest plan
/// window is a week, and this leaves room for a reset read late in it.
pub(crate) const FURTHEST: Duration = Duration::from_secs(10 * 86_400);

/// What comes before the time in the message, lower-cased.
const MARKER: &str = "try again at ";

/// Lower-cased text of a limit on one model only: "You've hit your usage
/// limit for <model>. Switch to another model now, or try again at ...". Its
/// reset is that model's, not the account's, so none is confirmed.
const ONE_MODEL: &str = "usage limit for ";

const MONTHS: [&str; 12] = [
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];

/// The confirmed reset of the account logged in at `home`, after Codex said
/// `said` about its usage limit at `said_at`.
pub(crate) async fn confirmed(
    home: Option<&Path>,
    said: &str,
    said_at: Timestamp,
    clock: &dyn Clock,
) -> Option<Timestamp> {
    let usage = usage::body(home).await;
    let zone = TimeZone::try_system();
    if let Err(error) = &zone {
        tracing::debug!(%error, "this machine's time zone is not known");
    }
    // Now, after the read, which may take seconds: a reset that passed
    // meanwhile is no reason to wait.
    resolve(
        usage.as_deref(),
        said,
        said_at,
        clock.now(),
        zone.ok().as_ref(),
    )
}

/// The reset from the usage read at `now` if it settles which limit was
/// reached, otherwise the one `said` states in `zone`.
fn resolve(
    usage: Option<&str>,
    said: &str,
    said_at: Timestamp,
    now: Timestamp,
    zone: Option<&TimeZone>,
) -> Option<Timestamp> {
    // Neither source: a used-up window may be covered by credits, so beside
    // a limit on one model it does not show the account is out.
    if said.to_ascii_lowercase().contains(ONE_MODEL) {
        return None;
    }
    usage
        .and_then(|body| usage::exhausted_until(body, now.as_millis().div_euclid(1000)))
        .or_else(|| stated(said, said_at, now, zone?))
}

/// The reset `said` states, read on the clock of `zone`, if it states
/// exactly one and that is after `now`, by at most [`FURTHEST`]. A time
/// without a date is on the local day of `said_at`, when Codex wrote it,
/// which near midnight is not always the day it is read on.
///
/// Codex drops the seconds, so the reset is taken at the end of the stated
/// minute: a run started at its beginning could reach the limit again and
/// read the same minute, by then past.
fn stated(said: &str, said_at: Timestamp, now: Timestamp, zone: &TimeZone) -> Option<Timestamp> {
    // ASCII only, so offsets into it are offsets into `said` too.
    let lower = said.to_ascii_lowercase();
    let today = jiff::Timestamp::from_millisecond(said_at.as_millis())
        .ok()?
        .to_zoned_datetime(zone.clone())
        .date();
    let mut reset = None;
    for (at, _) in lower.match_indices(MARKER) {
        let Some(local) = local_time(&lower[at + MARKER.len()..], today) else {
            continue;
        };
        // A time the zone's clocks skip or show twice is not one instant.
        let AmbiguousOffset::Unambiguous { offset } = zone.to_ambiguous_timestamp(local).offset()
        else {
            return None;
        };
        let instant = Timestamp::from_millis(offset.to_timestamp(local).ok()?.as_millisecond())
            + Duration::from_secs(60);
        // The message repeated, on stdout and stderr, still states one.
        if reset.is_some_and(|earlier| earlier != instant) {
            return None;
        }
        reset = Some(instant);
    }
    reset.filter(|at| *at > now && *at <= now + FURTHEST)
}

/// The local time at the start of `rest`: "3:45 pm." on `today`, or "dec
/// 14th, 2026 3:45 pm.".
fn local_time(rest: &str, today: Date) -> Option<DateTime> {
    let mut words = rest.split_whitespace();
    let first = words.next()?;
    let (date, clock) = match MONTHS.iter().position(|month| *month == first) {
        Some(month) => {
            let day = words
                .next()?
                .trim_end_matches(',')
                .trim_end_matches(|c: char| c.is_ascii_alphabetic());
            let year = words.next()?.trim_end_matches(',');
            let date = Date::new(
                year.parse().ok()?,
                i8::try_from(month + 1).ok()?,
                day.parse().ok()?,
            )
            .ok()?;
            (date, words.next()?)
        }
        None => (today, first),
    };
    let (hour, minute) = clock.split_once(':')?;
    let digits = |text: &str| text.bytes().all(|byte| byte.is_ascii_digit());
    if !digits(hour) || !digits(minute) || minute.len() != 2 {
        return None;
    }
    let hour: i8 = hour.parse().ok()?;
    if !(1..=12).contains(&hour) {
        return None;
    }
    let afternoon = match words
        .next()?
        .trim_end_matches(|c: char| !c.is_ascii_alphabetic())
    {
        "am" => 0,
        "pm" => 12,
        _ => return None,
    };
    let time = Time::new(hour % 12 + afternoon, minute.parse().ok()?, 0, 0).ok()?;
    Some(date.to_datetime(time))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// A timestamp from RFC 3339 text.
    fn at(text: &str) -> Timestamp {
        Timestamp::from_millis(text.parse::<jiff::Timestamp>().unwrap().as_millisecond())
    }

    fn zone(name: &str) -> TimeZone {
        jiff::tz::db().get(name).unwrap()
    }

    /// What `said` states when it is read the moment it was said.
    fn stated_now(said: &str, now: Timestamp, zone: &TimeZone) -> Option<Timestamp> {
        stated(said, now, now, zone)
    }

    const WEEKLY: &str = "You\u{2019}ve hit your usage limit. Upgrade to Pro \
        (https://chatgpt.com/explore/pro), visit https://chatgpt.com/settings/usage to purchase \
        more credits or try again at Dec 14th, 2026 3:38 PM.";

    #[test]
    fn a_reset_on_the_same_day_is_read_on_the_worker_s_clock() {
        let kathmandu = zone("Asia/Kathmandu");
        let now = at("2026-12-09T03:30:00+05:45");
        assert_eq!(
            stated_now(
                "You've hit your usage limit. Try again at 3:38 PM.",
                now,
                &kathmandu
            ),
            Some(at("2026-12-09T15:39:00+05:45")),
            "the end of the stated minute"
        );
        for (said, reset) in [
            ("try again at 12:05 AM.", "2026-12-09T00:06:00+05:45"),
            ("try again at 12:05 PM.", "2026-12-09T12:06:00+05:45"),
            ("or try again at 11:59 PM.", "2026-12-10T00:00:00+05:45"),
        ] {
            let now = at("2026-12-09T00:01:00+05:45");
            assert_eq!(stated_now(said, now, &kathmandu), Some(at(reset)), "{said}");
        }
    }

    #[test]
    fn a_weekly_reset_days_away_is_one_instant_whatever_the_hub_s_zone() {
        // The worker is where Codex ran; the hub only ever gets the instant.
        for (worker, now, reset) in [
            (
                "Asia/Kathmandu",
                "2026-12-09T03:30:00+05:45",
                "2026-12-14T09:54:00Z",
            ),
            (
                "America/Los_Angeles",
                "2026-12-09T03:30:00-08:00",
                "2026-12-14T23:39:00Z",
            ),
            ("UTC", "2026-12-09T03:30:00Z", "2026-12-14T15:39:00Z"),
        ] {
            assert_eq!(
                stated_now(WEEKLY, at(now), &zone(worker)),
                Some(at(reset)),
                "{worker}"
            );
        }
        // Across a change of clocks: the offset is the reset day's.
        assert_eq!(
            stated_now(
                "try again at Nov 4th, 2026 3:38 PM.",
                at("2026-10-28T12:00:00-04:00"),
                &zone("America/New_York")
            ),
            Some(at("2026-11-04T20:39:00Z"))
        );
    }

    #[test]
    fn a_reset_across_new_year_keeps_its_year() {
        let said = "You've hit your usage limit. Try again at Jan 2nd, 2027 9:05 AM.";
        assert_eq!(
            stated_now(
                said,
                at("2026-12-30T22:00:00-08:00"),
                &zone("America/Los_Angeles")
            ),
            Some(at("2027-01-02T09:06:00-08:00"))
        );
        // The worker is in the new year already, and the hub (UTC) is not:
        // "today" is the worker's.
        assert_eq!(
            stated_now(
                "try again at 1:15 AM.",
                at("2026-12-31T18:45:00Z"),
                &zone("Asia/Kathmandu")
            ),
            Some(at("2027-01-01T01:16:00+05:45"))
        );
        // And the other way round: still the old year on the worker.
        assert_eq!(
            stated_now(
                "try again at Jan 1st, 2027 12:30 AM.",
                at("2027-01-01T07:00:00Z"),
                &zone("America/Los_Angeles")
            ),
            Some(at("2027-01-01T00:31:00-08:00"))
        );
    }

    #[test]
    fn a_missing_past_or_unclear_reset_is_none() {
        let utc = TimeZone::UTC;
        let now = at("2026-12-09T16:00:00Z");
        for said in [
            "You've hit your usage limit.",
            "You've hit your usage limit. Try again later.",
            "Your workspace is out of credits. Add credits to continue.",
            // Past: earlier today, and a date gone by.
            "try again at 3:38 PM.",
            "try again at Dec 8th, 2026 3:38 PM.",
            // Not a time.
            "try again at 25:00 PM.",
            "try again at 3:7 PM.",
            "try again at 3:38.",
            "try again at Dec 14th 3:38 PM.",
            "try again at Feb 30th, 2027 3:38 PM.",
            // Two different times.
            "try again at 5:00 PM. try again at 6:00 PM.",
        ] {
            assert_eq!(stated_now(said, now, &utc), None, "{said}");
        }
        // The same message twice is one reset.
        assert_eq!(
            stated_now(&format!("{WEEKLY}; Error: {WEEKLY}"), now, &utc),
            Some(at("2026-12-14T15:39:00Z"))
        );
        // A local time the clocks show twice, and one they skip.
        let new_york = zone("America/New_York");
        for said in [
            "try again at Nov 1st, 2026 1:30 AM.",
            "try again at Mar 14th, 2027 2:30 AM.",
        ] {
            assert_eq!(
                stated_now(said, at("2026-10-30T12:00:00-04:00"), &new_york),
                None,
                "{said}"
            );
        }
    }

    #[test]
    fn a_stated_reset_more_than_ten_days_away_is_not_believed() {
        let utc = TimeZone::UTC;
        let now = at("2026-12-09T03:30:00Z");
        // The end of the stated minute is exactly ten days away.
        assert_eq!(
            stated_now("try again at Dec 19th, 2026 3:29 AM.", now, &utc),
            Some(at("2026-12-19T03:30:00Z"))
        );
        // A minute more, and the hub's fallback cooldown applies instead.
        assert_eq!(
            stated_now("try again at Dec 19th, 2026 3:30 AM.", now, &utc),
            None
        );
        assert_eq!(
            stated_now("try again at Dec 9th, 2027 3:30 AM.", now, &utc),
            None
        );
    }

    #[test]
    fn a_time_of_day_is_on_the_day_it_was_said_not_the_day_it_is_read() {
        // Said seconds before local midnight; Codex may take until after it
        // to exit. Read then, the reset is not tomorrow night's.
        let kathmandu = zone("Asia/Kathmandu");
        let said = "You've hit your usage limit. Try again at 11:59 PM.";
        let said_at = at("2026-12-09T23:59:55+05:45");
        assert_eq!(
            stated(said, said_at, at("2026-12-09T23:59:58+05:45"), &kathmandu),
            Some(at("2026-12-10T00:00:00+05:45"))
        );
        assert_eq!(
            stated(said, said_at, at("2026-12-10T00:00:05+05:45"), &kathmandu),
            None,
            "passed, so the fallback cooldown, not a day's wait"
        );
    }

    #[test]
    fn the_usage_read_is_preferred_when_it_shows_the_limit_reached() {
        let now = at("2026-12-09T03:30:00Z");
        let secs = now.as_millis() / 1000;
        let weekly_reset = secs + 5 * 86_400;
        let usage = |weekly_used: u32| {
            json!({"rate_limit": {
                "primary_window": {"used_percent": 12, "limit_window_seconds": 18_000, "reset_at": secs + 600},
                "secondary_window": {"used_percent": weekly_used, "limit_window_seconds": 604_800, "reset_at": weekly_reset},
            }})
            .to_string()
        };
        let said = "You've hit your usage limit. Try again at 3:38 PM.";
        let utc = TimeZone::UTC;
        assert_eq!(
            resolve(Some(&usage(100)), said, now, now, Some(&utc)),
            Some(Timestamp::from_millis(weekly_reset * 1000)),
            "the weekly window is used up, whatever the text says"
        );
        // It needs no zone.
        assert_eq!(
            resolve(Some(&usage(100)), said, now, now, None),
            Some(Timestamp::from_millis(weekly_reset * 1000))
        );
        // No window is used up, or nothing was read: what Codex said.
        for usage in [Some(usage(80)), None] {
            assert_eq!(
                resolve(usage.as_deref(), said, now, now, Some(&utc)),
                Some(at("2026-12-09T15:39:00Z"))
            );
        }
        assert_eq!(resolve(None, said, now, now, None), None);
        // A used-up window resetting further away than any plan window is
        // not believed either: what Codex said.
        let far = json!({"rate_limit": {
            "secondary_window": {"used_percent": 100, "reset_at": secs + 11 * 86_400},
        }})
        .to_string();
        assert_eq!(
            resolve(Some(&far), said, now, now, Some(&utc)),
            Some(at("2026-12-09T15:39:00Z"))
        );
        assert_eq!(
            resolve(
                Some(&usage(80)),
                "Usage limit reached.",
                now,
                now,
                Some(&utc)
            ),
            None
        );
        // One model's limit confirms nothing for the account, from either
        // source, even beside a used-up window.
        let one_model = "You've hit your usage limit for GPT-5.3-Codex-Spark. Switch to another \
            model now, or try again at Dec 14th, 2026 3:38 PM.";
        for usage in [Some(usage(100)), Some(usage(80)), None] {
            assert_eq!(
                resolve(usage.as_deref(), one_model, now, now, Some(&utc)),
                None
            );
        }
    }
}
