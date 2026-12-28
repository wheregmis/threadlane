//! [`TimerStore`] on the hub database (Plan.md §7).

use async_trait::async_trait;
use serde_json::json;
use threadlane_core::ids::{EventId, ProjectId, TimerId};
use threadlane_core::model::{
    BackendKind, EventKind, Inserted, MAX_MISSED_GRACE_MINUTES, NewEvent, NewTimer, PrWatch,
    Recurrence, Timer, TimerCategory, TimerCreator, TimerStatus, Trust,
};
use threadlane_core::store::{StoreError, StoreResult, TimerStore};
use threadlane_core::time::Timestamp;
use turso::{Connection, Row};

use crate::HubDb;
use crate::db::{exec, query_all, query_one, query_opt};
use crate::decision::{expire_in, expiring_decision};
use crate::inbox::{insert_event_in, insert_event_with_skip_in};
use crate::row::{Cols, json_text, opt_raw, params};

/// Why a watched routine's occurrence was skipped (#910).
pub const PR_UNCHANGED: &str = "Checked, no change.";

/// Why a routine's occurrence was skipped because nothing it looks at
/// changed since its last handled run (T-0853).
pub const INPUTS_UNCHANGED: &str = "Checked, nothing changed since the last handled run.";

/// The inputs fingerprint a routine's last handled occurrence recorded, and
/// when that occurrence fired.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandledInputs {
    pub fingerprint: String,
    pub at: Timestamp,
}

/// A routine occurrence the hub found unchanged (T-0853): its inputs
/// fingerprint, the note it records (`note["fingerprint"]`), and how long
/// since the last handled run it may still be skipped.
#[derive(Debug, Clone, Copy)]
pub struct QuietInputs<'a> {
    pub fingerprint: &'a str,
    pub note: &'a serde_json::Value,
    pub max_age_ms: i64,
}

/// What a fired routine occurrence records of the hub's checks.
#[derive(Debug, Clone, Copy, Default)]
pub struct FireNotes<'a> {
    /// The pull-request watch's read (#910).
    pub pr_watch: Option<&'a serde_json::Value>,
    /// The inputs fingerprint or why there is none (T-0853).
    pub inputs: Option<&'a serde_json::Value>,
}

/// Why a routine occurrence records a receipt and wakes nothing.
enum Skip<'a> {
    /// More than its grace late.
    Late,
    /// Its pull request is as the last handled run saw it, with what was read.
    Unchanged {
        expected: &'a PrWatch,
        note: &'a serde_json::Value,
    },
    /// Nothing the routine looks at changed since its last handled run,
    /// which fired less than `max_age_ms` ago.
    Quiet(QuietInputs<'a>),
}

/// Source name of `timer_fired` events.
pub const TIMER_SOURCE: &str = "timer";

pub(crate) const TIMER_FIELDS: &str =
    "id, project_id, lane_id, agent_id, task_ref, category, due_at,
    recurrence, instruction, status, created_by, created_by_call, last_fired_at, fire_count,
    requested, missed_grace_minutes, watch_pr, triage_model, triage_backend";

pub(crate) fn decode_timer(row: &Row) -> StoreResult<Timer> {
    let c = Cols(row);
    Ok(Timer {
        id: c.id(0)?,
        project_id: c.id(1)?,
        lane_id: c.id(2)?,
        agent_id: c.opt_id(3)?,
        task_ref: c.opt_id(4)?,
        category: c.parse(5)?,
        due_at: c.ts(6)?,
        recurrence: c.opt_de(7)?,
        instruction: c.text(8)?,
        status: c.parse(9)?,
        created_by: c.parse(10)?,
        created_by_call: c.opt_text(11)?,
        last_fired_at: c.opt_ts(12)?,
        fire_count: c.u32(13)?,
        requested: c.bool(14)?,
        missed_grace_minutes: c
            .opt_i64(15)?
            .map(u16::try_from)
            .transpose()
            .map_err(|_| StoreError::Corrupt("invalid stored missed-run grace".into()))?,
        watch_pr: c.opt_de(16)?,
        triage_model: c.opt_text(17)?,
        // An unknown backend (from a newer hub) runs on any backend.
        triage_backend: c
            .opt_text(18)?
            .and_then(|backend| backend.parse::<BackendKind>().ok()),
    })
}

async fn timer_in(conn: &Connection, id: TimerId) -> StoreResult<Option<Timer>> {
    query_opt(
        conn,
        &format!("SELECT {TIMER_FIELDS} FROM timers WHERE id = ?1"),
        params![id.get()],
        decode_timer,
    )
    .await
}

/// The event id of one occurrence. Derived from the timer and its due time, so
/// a crash and retry cannot fire an occurrence twice (Plan.md §7.3).
fn occurrence_id(id: TimerId, occurrence: Timestamp) -> String {
    format!("{id}:{}", occurrence.as_millis())
}

/// Moves a timer from `from` to `to`, leaving one already at `to` as it is;
/// one in any other status has ended. `due_at` replaces its due time.
async fn set_status(
    db: &HubDb,
    id: TimerId,
    from: TimerStatus,
    to: TimerStatus,
    due_at: Option<Timestamp>,
) -> StoreResult<Timer> {
    let tx = db.db.begin().await?;
    let timer = timer_in(tx.conn(), id)
        .await?
        .ok_or_else(|| StoreError::not_found("timer", id))?;
    if timer.status == to {
        return Ok(timer);
    }
    if timer.status != from {
        return Err(StoreError::Conflict(format!(
            "timer {id} is {}, so it cannot become {to}",
            timer.status
        )));
    }
    exec(
        tx.conn(),
        "UPDATE timers SET status = ?1, due_at = ?2 WHERE id = ?3",
        params![
            to.as_str(),
            due_at.unwrap_or(timer.due_at).as_millis(),
            id.get()
        ],
    )
    .await?;
    let changed = timer_in(tx.conn(), id)
        .await?
        .ok_or_else(|| StoreError::not_found("timer", id))?;
    tx.commit().await?;
    Ok(changed)
}

/// Creates a timer inside the caller's transaction; a repeated
/// `created_by_call` returns the original.
pub(crate) async fn insert_timer_in(
    conn: &Connection,
    timer: &NewTimer,
    ask: Option<EventId>,
) -> StoreResult<Timer> {
    insert_timer_with_grace_in(conn, timer, ask, None).await
}

async fn insert_timer_with_grace_in(
    conn: &Connection,
    timer: &NewTimer,
    ask: Option<EventId>,
    grace_minutes: Option<u16>,
) -> StoreResult<Timer> {
    if timer.category != TimerCategory::FollowUp && timer.recurrence.is_none() {
        return Err(StoreError::Invalid("a schedule needs a recurrence".into()));
    }
    if let Some(call) = &timer.created_by_call {
        let existing = query_opt(
            conn,
            &format!("SELECT {TIMER_FIELDS} FROM timers WHERE created_by_call = ?1"),
            params![call.as_str()],
            decode_timer,
        )
        .await?;
        if let Some(existing) = existing {
            return Ok(existing);
        }
    }
    query_one(
        conn,
        &format!(
            "INSERT INTO timers (id, project_id, lane_id, agent_id, task_ref, category, due_at,
                 recurrence, instruction, status, created_by, created_by_call, requested, space_lead_event,
                 missed_grace_minutes)
             VALUES ({}, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'active', ?9, ?10, ?11, ?12, ?13)
             RETURNING {TIMER_FIELDS}",
            crate::db::next_id_sql!("timers")
        ),
        params![
            timer.project_id.get(),
            timer.lane_id.get(),
            opt_raw(timer.agent_id, |id| id.get()),
            opt_raw(timer.task_ref, |id| id.get()),
            timer.category.as_str(),
            timer.due_at.as_millis(),
            timer.recurrence.as_ref().map(json_text).transpose()?,
            timer.instruction.as_str(),
            timer.created_by.as_str(),
            timer.created_by_call.as_deref(),
            timer.requested,
            opt_raw(ask, |id| id.get()),
            grace_minutes.map(i64::from),
        ],
        decode_timer,
    )
    .await
}

impl HubDb {
    /// Creates an owner routine that skips automatic occurrences outside the grace.
    pub async fn create_routine_skipping_late(
        &self,
        timer: &NewTimer,
        grace_minutes: u16,
    ) -> StoreResult<Timer> {
        if timer.category != TimerCategory::Schedule || timer.created_by != TimerCreator::User {
            return Err(StoreError::Invalid(
                "Only owner-created routines can skip missed runs.".into(),
            ));
        }
        if !(1..=MAX_MISSED_GRACE_MINUTES).contains(&grace_minutes) {
            return Err(StoreError::Invalid(format!(
                "Missed-run grace must be from 1 to {MAX_MISSED_GRACE_MINUTES} minutes."
            )));
        }
        let tx = self.db.begin().await?;
        let saved = insert_timer_with_grace_in(tx.conn(), timer, None, Some(grace_minutes)).await?;
        tx.commit().await?;
        Ok(saved)
    }

    /// Atomically advance past downtime and record one skipped receipt. It never becomes
    /// a pending event, never increments the fired count, and never wakes a lane.
    pub async fn skip_late_routine(
        &self,
        id: TimerId,
        occurrence: Timestamp,
        next: Timestamp,
        now: Timestamp,
    ) -> StoreResult<()> {
        self.skip_routine(id, occurrence, next, now, Skip::Late)
            .await
            .map(|_| ())
    }

    /// Like [`Self::skip_late_routine`], for a pull-request watch whose pull
    /// request is as the last handled run saw it (#910): one skipped receipt
    /// saying it was checked with no change, carrying `watch` (the
    /// repository, number and snapshot read), and no wake.
    pub async fn skip_unchanged_routine(
        &self,
        id: TimerId,
        occurrence: Timestamp,
        next: Timestamp,
        now: Timestamp,
        expected: &PrWatch,
        note: &serde_json::Value,
    ) -> StoreResult<bool> {
        self.skip_routine(
            id,
            occurrence,
            next,
            now,
            Skip::Unchanged { expected, note },
        )
        .await
    }

    /// Like [`Self::skip_unchanged_routine`], for an ordinary routine whose
    /// inputs fingerprint equals the one its last handled occurrence
    /// recorded, less than `quiet.max_age_ms` ago (T-0853). `Ok(false)` when that no longer holds: the caller fires.
    pub async fn skip_quiet_routine(
        &self,
        id: TimerId,
        occurrence: Timestamp,
        next: Timestamp,
        now: Timestamp,
        quiet: QuietInputs<'_>,
    ) -> StoreResult<bool> {
        self.skip_routine(id, occurrence, next, now, Skip::Quiet(quiet))
            .await
    }

    /// The inputs fingerprint routine `id`'s last scheduled, non-skipped
    /// occurrence recorded, if a run consumed it and committed.
    pub async fn handled_routine_inputs(&self, id: TimerId) -> StoreResult<Option<HandledInputs>> {
        let conn = self.db.reader()?;
        handled_inputs_in(&conn, id).await
    }

    /// What a routine's lead would look at in the hub itself (T-0853): every
    /// task of its project with its status, the project's pending
    /// decisions, and the newest event on the routine's lane that is not a
    /// routine occurrence. The hub adds GitHub's side and hashes the lot.
    pub async fn routine_inputs(&self, timer: &Timer) -> StoreResult<serde_json::Value> {
        let conn = self.db.reader()?;
        let tasks = query_all(
            &conn,
            "SELECT id, status, COALESCE(waiting_reason, '') FROM tasks
              WHERE project_id = ?1 ORDER BY id",
            params![timer.project_id.get()],
            |row| {
                let c = Cols(row);
                Ok(json!([c.i64(0)?, c.text(1)?, c.text(2)?]))
            },
        )
        .await?;
        let decisions = query_all(
            &conn,
            "SELECT id FROM decisions WHERE project_id = ?1 AND status = 'pending' ORDER BY id",
            params![timer.project_id.get()],
            |row| Cols(row).i64(0),
        )
        .await?;
        let event = query_one(
            &conn,
            "SELECT MAX(id) FROM events
              WHERE lane_id = ?1 AND NOT (source = ?2 AND kind = 'timer_fired')",
            params![timer.lane_id.get(), TIMER_SOURCE],
            |row| Cols(row).opt_i64(0),
        )
        .await?;
        Ok(json!({"tasks": tasks, "decisions": decisions, "last_event": event}))
    }

    async fn skip_routine(
        &self,
        id: TimerId,
        occurrence: Timestamp,
        next: Timestamp,
        now: Timestamp,
        skip: Skip<'_>,
    ) -> StoreResult<bool> {
        if next <= now || next <= occurrence {
            return Err(StoreError::Invalid(
                "the next routine occurrence must be in the future".into(),
            ));
        }
        let tx = self.db.begin().await?;
        let conn = tx.conn();
        let timer = timer_in(conn, id)
            .await?
            .ok_or_else(|| StoreError::not_found("timer", id))?;
        let still = match &skip {
            Skip::Late => timer.skips_late_at(now),
            Skip::Unchanged { expected, .. } => timer.watch_pr.as_deref() == Some(*expected),
            Skip::Quiet(_) => timer.watch_pr.is_none(),
        };
        if timer.due_at != occurrence || timer.status != TimerStatus::Active || !still {
            return Err(StoreError::Conflict(format!(
                "routine {id} changed before it could be skipped"
            )));
        }
        if let Skip::Unchanged { expected, note } = &skip {
            let snapshot = note["snapshot"].as_str();
            if snapshot.is_none()
                || handled_pr_snapshot_in(conn, id, expected).await?.as_deref() != snapshot
            {
                tx.commit().await?;
                return Ok(false);
            }
        }
        if let Skip::Quiet(quiet) = &skip {
            let handled = handled_inputs_in(conn, id).await?;
            let fresh = handled.is_some_and(|handled| {
                handled.fingerprint == quiet.fingerprint
                    && quiet.note["fingerprint"].as_str() == Some(quiet.fingerprint)
                    && now.as_millis() - handled.at.as_millis() < quiet.max_age_ms
            });
            if !fresh {
                tx.commit().await?;
                return Ok(false);
            }
        }
        let changed = exec(
            conn,
            "UPDATE timers SET due_at = ?1 WHERE id = ?2 AND status = 'active' AND due_at = ?3
             AND EXISTS (SELECT 1 FROM projects p WHERE p.id = timers.project_id AND p.archived_at IS NULL)",
            params![next.as_millis(), id.get(), occurrence.as_millis()],
        ).await?;
        if changed != 1 {
            return Err(StoreError::Conflict(format!(
                "routine {id} cannot be skipped at {occurrence}"
            )));
        }
        let mut payload = json!({
            "timer_id": id, "category": timer.category, "instruction": timer.instruction,
            "occurrence": occurrence, "created_by": timer.created_by, "next_due_at": next,
        });
        let reason = match skip {
            Skip::Late => {
                let grace = timer.missed_grace_minutes.expect("skip has a grace");
                payload["grace_minutes"] = json!(grace);
                format!("Skipped because it was more than {grace} minutes late.")
            }
            Skip::Unchanged { note, .. } => {
                payload["pr_watch"] = note.clone();
                PR_UNCHANGED.to_owned()
            }
            Skip::Quiet(quiet) => {
                payload["inputs"] = quiet.note.clone();
                INPUTS_UNCHANGED.to_owned()
            }
        };
        let receipt = insert_event_with_skip_in(
            conn,
            &NewEvent {
                project_id: timer.project_id,
                lane_id: timer.lane_id,
                source: TIMER_SOURCE.into(),
                source_event_id: occurrence_id(id, occurrence),
                kind: EventKind::TimerFired,
                trust: Trust::System,
                requested: false,
                session_ref: None,
                decision_ref: None,
                reply_to_ref: None,
                received_at: now,
                payload,
            },
            Some(&reason),
        )
        .await?;
        if !matches!(receipt, Inserted::New(_)) {
            return Err(StoreError::Conflict(format!(
                "routine {id} already recorded {occurrence}"
            )));
        }
        tx.commit().await?;
        Ok(true)
    }

    /// Marks an owner routine as a read-only watch of `watch`, or with
    /// `None` as an ordinary routine again (#910).
    pub async fn set_routine_pr_watch(
        &self,
        id: TimerId,
        watch: Option<&PrWatch>,
    ) -> StoreResult<Timer> {
        if let Some(watch) = watch
            && (watch.number == 0 || !PrWatch::valid_repository(&watch.repository))
        {
            return Err(StoreError::Invalid(format!(
                "{watch} is not a pull request: expected owner/name#number"
            )));
        }
        let tx = self.db.begin().await?;
        let conn = tx.conn();
        let timer = timer_in(conn, id)
            .await?
            .ok_or_else(|| StoreError::not_found("timer", id))?;
        if timer.category != TimerCategory::Schedule
            || timer.created_by != TimerCreator::User
            || timer.recurrence.is_none()
            || !matches!(timer.status, TimerStatus::Active | TimerStatus::Paused)
        {
            return Err(StoreError::Invalid(
                "Only an active or paused routine of yours can watch a pull request.".into(),
            ));
        }
        let stored = watch
            .map(serde_json::to_string)
            .transpose()
            .map_err(|error| StoreError::Invalid(error.to_string()))?;
        exec(
            conn,
            "UPDATE timers SET watch_pr = ?1 WHERE id = ?2",
            params![
                stored.map_or(turso::Value::Null, turso::Value::Text),
                id.get()
            ],
        )
        .await?;
        let saved = timer_in(conn, id)
            .await?
            .ok_or_else(|| StoreError::not_found("timer", id))?;
        tx.commit().await?;
        Ok(saved)
    }

    /// Names an owner routine's own triage model and the backend that runs
    /// it, or with no model lets it follow the project's setting for
    /// routines. `model` is already checked; `backend` is dropped without one.
    pub async fn set_routine_triage_model(
        &self,
        id: TimerId,
        model: Option<&str>,
        backend: Option<BackendKind>,
    ) -> StoreResult<Timer> {
        let tx = self.db.begin().await?;
        let conn = tx.conn();
        let timer = timer_in(conn, id)
            .await?
            .ok_or_else(|| StoreError::not_found("timer", id))?;
        if timer.category != TimerCategory::Schedule
            || timer.created_by != TimerCreator::User
            || timer.recurrence.is_none()
            || !matches!(timer.status, TimerStatus::Active | TimerStatus::Paused)
        {
            return Err(StoreError::Invalid(
                "Only an active or paused routine of yours can have a triage model.".into(),
            ));
        }
        exec(
            conn,
            "UPDATE timers SET triage_model = ?1, triage_backend = ?3 WHERE id = ?2",
            params![
                model.map_or(turso::Value::Null, |model| turso::Value::Text(
                    model.to_owned()
                )),
                id.get(),
                backend
                    .filter(|_| model.is_some())
                    .map_or(turso::Value::Null, |backend| turso::Value::Text(
                        backend.as_str().to_owned()
                    ))
            ],
        )
        .await?;
        let saved = timer_in(conn, id)
            .await?
            .ok_or_else(|| StoreError::not_found("timer", id))?;
        tx.commit().await?;
        Ok(saved)
    }

    /// Queues an owner-triggered occurrence without moving the scheduler cursor.
    pub async fn run_routine_once(
        &self,
        id: TimerId,
        request: &str,
        now: Timestamp,
    ) -> StoreResult<Timer> {
        let tx = self.db.begin().await?;
        let conn = tx.conn();
        let routine = timer_in(conn, id)
            .await?
            .ok_or_else(|| StoreError::not_found("timer", id))?;
        crate::org::require_active_project(conn, routine.project_id).await?;
        if routine.category != TimerCategory::Schedule
            || !matches!(routine.status, TimerStatus::Paused | TimerStatus::Active)
        {
            return Err(StoreError::Invalid(
                "Only an active or paused routine can run once.".into(),
            ));
        }
        let inserted = insert_event_in(conn, &NewEvent {
            project_id: routine.project_id, lane_id: routine.lane_id,
            source: TIMER_SOURCE.into(), source_event_id: format!("{id}:manual:{request}"),
            kind: EventKind::TimerFired, trust: Trust::System, requested: true,
            payload: json!({"timer_id":id,"category":routine.category,"instruction":routine.instruction,
                "occurrence":now,"task_ref":routine.task_ref,"created_by":routine.created_by,"manual":true}),
            session_ref: None, decision_ref: None, reply_to_ref: None, received_at: now,
        }).await?;
        if matches!(inserted, Inserted::New(_)) {
            exec(
                conn,
                "UPDATE timers SET last_fired_at=?1, fire_count=fire_count+1 WHERE id=?2",
                params![now.as_millis(), id.get()],
            )
            .await?;
        }
        let result = timer_in(conn, id)
            .await?
            .ok_or_else(|| StoreError::not_found("timer", id))?;
        tx.commit().await?;
        Ok(result)
    }

    /// Changes an active or paused timer's instruction, and a routine's recurrence
    /// with the due time it moves to. Its status and history stay as they are; a
    /// timer that has ended cannot change.
    pub async fn edit_timer(
        &self,
        id: TimerId,
        instruction: Option<&str>,
        recurrence: Option<(&Recurrence, Timestamp)>,
    ) -> StoreResult<Timer> {
        let tx = self.db.begin().await?;
        let conn = tx.conn();
        let timer = timer_in(conn, id)
            .await?
            .ok_or_else(|| StoreError::not_found("timer", id))?;
        if !matches!(timer.status, TimerStatus::Active | TimerStatus::Paused) {
            return Err(StoreError::Conflict(format!(
                "timer {id} is {}, so it cannot change",
                timer.status
            )));
        }
        if recurrence.is_some() && timer.category != TimerCategory::Schedule {
            return Err(StoreError::Invalid(format!(
                "timer {id} is not a routine, so it has no recurrence to change"
            )));
        }
        let (recurrence, due_at) = match recurrence {
            Some((recurrence, due_at)) => (Some(json_text(recurrence)?), due_at),
            None => (None, timer.due_at),
        };
        exec(
            conn,
            "UPDATE timers SET instruction = COALESCE(?1, instruction),
                 recurrence = COALESCE(?2, recurrence), due_at = ?3 WHERE id = ?4",
            params![instruction, recurrence, due_at.as_millis(), id.get()],
        )
        .await?;
        let changed = timer_in(conn, id)
            .await?
            .ok_or_else(|| StoreError::not_found("timer", id))?;
        tx.commit().await?;
        Ok(changed)
    }

    /// Saves a follow-up and the space Lead's ask that it continues.
    pub async fn create_timer_for_ask(
        &self,
        timer: &NewTimer,
        ask: Option<EventId>,
    ) -> StoreResult<Timer> {
        let tx = self.db.begin().await?;
        let created = insert_timer_in(tx.conn(), timer, ask).await?;
        tx.commit().await?;
        Ok(created)
    }
}

// Only the last scheduled, non-skipped occurrence counts. A missing or
// uncommitted result cannot make an occurrence unchanged.
async fn handled_pr_snapshot_in(
    conn: &Connection,
    id: TimerId,
    expected: &PrWatch,
) -> StoreResult<Option<String>> {
    let last = query_opt(
        conn,
        "SELECT json_extract(e.payload, '$.pr_watch.snapshot'),
                json_extract(e.payload, '$.pr_watch.repository'),
                json_extract(e.payload, '$.pr_watch.number'),
                (SELECT r.status FROM run_events re JOIN runs r ON r.id = re.run_id
                  WHERE re.event_id = e.id ORDER BY r.id DESC LIMIT 1)
           FROM events e
          WHERE e.source = ?1 AND e.kind = 'timer_fired' AND e.status <> 'skipped'
            AND json_extract(e.payload, '$.timer_id') = ?2
            AND json_extract(e.payload, '$.manual') IS NULL
          ORDER BY e.id DESC LIMIT 1",
        params![TIMER_SOURCE, id.get()],
        |row| {
            let c = Cols(row);
            Ok((
                c.opt_text(0)?,
                c.opt_text(1)?,
                c.opt_i64(2)?,
                c.opt_text(3)?,
            ))
        },
    )
    .await?;
    Ok(match last {
        Some((Some(snapshot), Some(repository), Some(number), Some(status)))
            if status == "committed"
                && repository == expected.repository
                && u64::try_from(number).ok() == Some(expected.number) =>
        {
            Some(snapshot)
        }
        _ => None,
    })
}

// Like `handled_pr_snapshot_in`, for the inputs fingerprint (T-0853).
async fn handled_inputs_in(conn: &Connection, id: TimerId) -> StoreResult<Option<HandledInputs>> {
    let last = query_opt(
        conn,
        "SELECT json_extract(e.payload, '$.inputs.fingerprint'), e.received_at,
                (SELECT r.status FROM run_events re JOIN runs r ON r.id = re.run_id
                  WHERE re.event_id = e.id ORDER BY r.id DESC LIMIT 1)
           FROM events e
          WHERE e.source = ?1 AND e.kind = 'timer_fired' AND e.status <> 'skipped'
            AND json_extract(e.payload, '$.timer_id') = ?2
            AND json_extract(e.payload, '$.manual') IS NULL
          ORDER BY e.id DESC LIMIT 1",
        params![TIMER_SOURCE, id.get()],
        |row| {
            let c = Cols(row);
            Ok((c.opt_text(0)?, c.ts(1)?, c.opt_text(2)?))
        },
    )
    .await?;
    Ok(match last {
        Some((Some(fingerprint), at, Some(status))) if status == "committed" => {
            Some(HandledInputs { fingerprint, at })
        }
        _ => None,
    })
}

impl HubDb {
    /// Fire only if the scheduler's captured watch still matches. Include
    /// the result before committing the event and advancing the timer.
    pub async fn fire_checked(
        &self,
        id: TimerId,
        occurrence: Timestamp,
        next_due_at: Option<Timestamp>,
        now: Timestamp,
        expected: Option<&PrWatch>,
        notes: FireNotes<'_>,
    ) -> StoreResult<Inserted> {
        self.fire_impl(
            id,
            occurrence,
            next_due_at,
            now,
            Some((expected, notes.pr_watch)),
            notes.inputs,
        )
        .await
    }

    async fn fire_impl(
        &self,
        id: TimerId,
        occurrence: Timestamp,
        next_due_at: Option<Timestamp>,
        now: Timestamp,
        watch: Option<(Option<&PrWatch>, Option<&serde_json::Value>)>,
        inputs: Option<&serde_json::Value>,
    ) -> StoreResult<Inserted> {
        let source_event_id = occurrence_id(id, occurrence);
        let tx = self.db.begin().await?;
        let conn = tx.conn();
        let existing = query_opt(
            conn,
            "SELECT id FROM events WHERE source = ?1 AND source_event_id = ?2",
            params![TIMER_SOURCE, source_event_id.as_str()],
            |row| Cols(row).id(0),
        )
        .await?;
        if let Some(existing) = existing {
            return Ok(Inserted::Duplicate(existing));
        }
        let timer = timer_in(conn, id)
            .await?
            .ok_or_else(|| StoreError::not_found("timer", id))?;
        if let Err(error) = crate::org::require_active_project(conn, timer.project_id).await {
            return Err(match error {
                StoreError::Invalid(message) => StoreError::Conflict(message),
                other => other,
            });
        }
        if timer.status != TimerStatus::Active || timer.due_at != occurrence {
            return Err(StoreError::Conflict(format!(
                "timer {id} is {} and due at {}, not at {occurrence}",
                timer.status, timer.due_at
            )));
        }
        if let Some((expected, _)) = watch
            && timer.watch_pr.as_deref() != expected
        {
            return Err(StoreError::Conflict(format!(
                "routine {id} changed its pull-request watch before it could fire"
            )));
        }
        // A decision's expiry fires no event of its own: it records the
        // decision declined, with its answer event (docs/milestone-9.md
        // decision 8).
        if let Some(decision) = timer
            .created_by_call
            .as_deref()
            .and_then(expiring_decision)
            .filter(|_| timer.created_by == TimerCreator::System)
        {
            exec(
                conn,
                "UPDATE timers SET status = 'done', last_fired_at = ?1, fire_count = fire_count + 1
                 WHERE id = ?2",
                params![now.as_millis(), id.get()],
            )
            .await?;
            let inserted = expire_in(conn, decision, now).await?;
            tx.commit().await?;
            return Ok(inserted);
        }
        let dreaming =
            timer.category == TimerCategory::Dreaming && timer.created_by == TimerCreator::System;
        match timer.category {
            TimerCategory::FollowUp => {
                exec(
                    conn,
                    "UPDATE timers SET status = 'done', last_fired_at = ?1, fire_count = fire_count + 1
                     WHERE id = ?2",
                    params![now.as_millis(), id.get()],
                )
                .await?;
            }
            TimerCategory::Schedule | TimerCategory::Dreaming => {
                let next = next_due_at.ok_or_else(|| {
                    StoreError::Invalid(format!("schedule {id} fired without a next occurrence"))
                })?;
                if next <= occurrence {
                    return Err(StoreError::Invalid(format!(
                        "schedule {id}: next occurrence {next} is not after {occurrence}"
                    )));
                }
                exec(
                    conn,
                    "UPDATE timers SET due_at = ?1, last_fired_at = ?2, fire_count = fire_count + 1
                     WHERE id = ?3",
                    params![next.as_millis(), now.as_millis(), id.get()],
                )
                .await?;
            }
        }
        if dreaming
            && let Some(event) = query_opt(
                conn,
                "SELECT id FROM events WHERE lane_id = ?1 AND kind = 'dream'
             AND source = 'timer' AND status = 'pending' LIMIT 1",
                params![timer.lane_id.get()],
                |row| Cols(row).id(0),
            )
            .await?
        {
            tx.commit().await?;
            return Ok(Inserted::Duplicate(event));
        }
        let mut payload = json!({
            "timer_id": id,
            "category": timer.category,
            "instruction": timer.instruction,
            "occurrence": occurrence,
            "task_ref": timer.task_ref,
            "created_by": timer.created_by,
        });
        if let Some((_, Some(note))) = watch {
            payload["pr_watch"] = note.clone();
        }
        if let Some(inputs) = inputs {
            payload["inputs"] = inputs.clone();
        }
        if timer.category == TimerCategory::FollowUp
            && let Some(ask) = query_one(
                conn,
                "SELECT space_lead_event FROM timers WHERE id = ?1",
                params![id.get()],
                |row| Cols(row).opt_id::<EventId>(0),
            )
            .await?
        {
            payload["space_lead_event"] = json!(ask);
        }
        let inserted = insert_event_in(
            conn,
            &NewEvent {
                project_id: timer.project_id,
                lane_id: timer.lane_id,
                source: TIMER_SOURCE.to_owned(),
                source_event_id,
                kind: if dreaming {
                    EventKind::Dream
                } else {
                    EventKind::TimerFired
                },
                payload,
                trust: Trust::System,
                requested: timer.requested,
                session_ref: None,
                decision_ref: None,
                reply_to_ref: None,
                received_at: now,
            },
        )
        .await?;
        if dreaming
            && timer.fire_count > 0
            && crate::dreaming::quiet_since_dream(conn, timer.project_id, now).await?
        {
            exec(conn,"UPDATE events SET status='skipped',status_reason='no new project evidence' WHERE id=?1",params![inserted.id().get()]).await?;
        }
        tx.commit().await?;
        Ok(inserted)
    }
}

#[async_trait]
impl TimerStore for HubDb {
    async fn create_timer(&self, timer: &NewTimer) -> StoreResult<Timer> {
        self.create_timer_for_ask(timer, None).await
    }

    async fn timer(&self, id: TimerId) -> StoreResult<Option<Timer>> {
        let conn = self.db.reader()?;
        timer_in(&conn, id).await
    }

    async fn due_timers(&self, now: Timestamp) -> StoreResult<Vec<Timer>> {
        let conn = self.db.reader()?;
        query_all(
            &conn,
            &format!(
                "SELECT {TIMER_FIELDS} FROM timers WHERE status = 'active' AND due_at <= ?1
                 AND EXISTS (SELECT 1 FROM projects p WHERE p.id = timers.project_id
                             AND p.archived_at IS NULL)
                 ORDER BY due_at, id"
            ),
            params![now.as_millis()],
            decode_timer,
        )
        .await
    }

    async fn fire(
        &self,
        id: TimerId,
        occurrence: Timestamp,
        next_due_at: Option<Timestamp>,
        now: Timestamp,
    ) -> StoreResult<Inserted> {
        self.fire_impl(id, occurrence, next_due_at, now, None, None)
            .await
    }

    async fn cancel_timer(&self, id: TimerId) -> StoreResult<()> {
        let tx = self.db.begin().await?;
        let changed = exec(
            tx.conn(),
            "UPDATE timers SET status = 'cancelled' WHERE id = ?1 AND status IN ('active', 'paused')",
            params![id.get()],
        )
        .await?;
        if changed == 0 && timer_in(tx.conn(), id).await?.is_none() {
            return Err(StoreError::not_found("timer", id));
        }
        tx.commit().await
    }

    async fn project_timers(&self, project_id: ProjectId) -> StoreResult<Vec<Timer>> {
        let conn = self.db.reader()?;
        query_all(
            &conn,
            &format!(
                "SELECT {TIMER_FIELDS} FROM timers
                 WHERE project_id = ?1 AND status IN ('active', 'paused')
                     AND created_by != 'system' ORDER BY id"
            ),
            params![project_id.get()],
            decode_timer,
        )
        .await
    }

    async fn pause_timer(&self, id: TimerId) -> StoreResult<Timer> {
        set_status(self, id, TimerStatus::Active, TimerStatus::Paused, None).await
    }

    async fn resume_timer(&self, id: TimerId, due_at: Option<Timestamp>) -> StoreResult<Timer> {
        set_status(self, id, TimerStatus::Paused, TimerStatus::Active, due_at).await
    }
}
