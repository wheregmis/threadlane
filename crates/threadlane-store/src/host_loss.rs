//! Runs that ended because their host was lost (#953).
//!
//! When a host goes offline or stops reporting in, the hub can save nothing
//! of the run's work: the worktree is on that host. The task's lane stays on
//! its host, so the next run there commits what the lost run left
//! uncommitted before its backend starts, and reports it here. The report is
//! kept on the lost run, shown in the task view, and told to the lead once
//! per streak of host losses. Repeated host losses also back the lane off,
//! so a flapping host is not retried at once each time.

use std::collections::HashMap;
use std::time::Duration;

use serde_json::json;
use threadlane_core::ids::{LaneId, RunId};
use threadlane_core::model::{KeptCommit, KeptWork, Lease};
use threadlane_core::store::{StoreError, StoreResult};
use threadlane_core::time::Timestamp;
use turso::Connection;

use crate::HubDb;
use crate::db::{exec, query_all, query_opt};
use crate::inbox::check_lease;
use crate::row::{Cols, params};
use crate::task::{lease_endings, task_of_lane, tell_lead};

/// From this many host losses in a row, the lane waits before its next run.
pub const HOST_LOSS_BACKOFF_FROM: i64 = 2;

/// The wait after [`HOST_LOSS_BACKOFF_FROM`] host losses in a row; it
/// doubles with each further one, up to [`HOST_LOSS_BACKOFF_MAX`].
const HOST_LOSS_BACKOFF_BASE: Duration = Duration::from_secs(30);

/// The longest wait between runs after host losses.
pub const HOST_LOSS_BACKOFF_MAX: Duration = Duration::from_secs(10 * 60);

/// The most checkpoint commits one report may hold.
const MAX_KEPT_COMMITS: usize = 64;

/// How long a lane waits before its next run after `endings` host losses in
/// a row; `None` below [`HOST_LOSS_BACKOFF_FROM`].
#[must_use]
pub fn host_loss_backoff(endings: i64) -> Option<Duration> {
    if endings < HOST_LOSS_BACKOFF_FROM {
        return None;
    }
    let doublings = u32::try_from(endings - HOST_LOSS_BACKOFF_FROM)
        .unwrap_or(u32::MAX)
        .min(16);
    Some(
        HOST_LOSS_BACKOFF_BASE
            .saturating_mul(1 << doublings)
            .min(HOST_LOSS_BACKOFF_MAX),
    )
}

/// Holds the lane back after `endings` host losses in a row.
pub(crate) async fn back_off(
    conn: &Connection,
    lane_id: LaneId,
    endings: i64,
    now: Timestamp,
) -> StoreResult<()> {
    let Some(delay) = host_loss_backoff(endings) else {
        return Ok(());
    };
    let until = now.as_millis() + i64::try_from(delay.as_millis()).unwrap_or(i64::MAX);
    exec(
        conn,
        "UPDATE lanes SET backoff_until = MAX(COALESCE(backoff_until, 0), ?1) WHERE id = ?2",
        params![until, lane_id.get()],
    )
    .await?;
    Ok(())
}

/// The runs of the lane's latest streak of lease endings among the runs
/// before `before` (all runs when `None`), oldest first, with what was kept
/// of each.
pub(crate) async fn streak(
    conn: &Connection,
    lane_id: LaneId,
    before: Option<RunId>,
) -> StoreResult<Vec<(RunId, Option<KeptWork>)>> {
    let before = before.map_or(i64::MAX, RunId::get);
    query_all(
        conn,
        "SELECT id, kept_work FROM runs WHERE lane_id = ?1 AND id < ?2 AND id > COALESCE((
             SELECT MAX(id) FROM runs WHERE lane_id = ?1 AND id < ?2
               AND (status != 'abandoned' OR error IS NULL OR error NOT LIKE 'lease ended%')), 0)
         ORDER BY id",
        params![lane_id.get(), before],
        |row| {
            let c = Cols(row);
            Ok((c.id(0)?, decode(c.opt_text(1)?.as_deref())))
        },
    )
    .await
}

fn decode(text: Option<&str>) -> Option<KeptWork> {
    text.and_then(|text| serde_json::from_str(text).ok())
}

/// What the streak of lease endings that paused a task kept, for the
/// owner and lead: one sentence, and each report's description.
pub(crate) async fn streak_summary(
    conn: &Connection,
    lane_id: LaneId,
) -> StoreResult<(String, Vec<String>)> {
    let kept: Vec<String> = streak(conn, lane_id, None)
        .await?
        .into_iter()
        .filter_map(|(run, kept)| {
            kept.filter(|kept| !kept.commits.is_empty())
                .map(|kept| format!("run {run}: {}", kept.describe()))
        })
        .collect();
    let sentence = if kept.is_empty() {
        "No partial work from these runs was kept yet. A lost host can't be reached, so \
         whatever the last run left uncommitted stays in the task's worktree on that host; \
         the next run there commits it to the task branch before it starts"
            .to_owned()
    } else {
        format!(
            "Partial work kept on the task branch: {}. Anything the last run left \
             uncommitted stays in the task's worktree on its host until the next run there \
             commits it",
            kept.join("; ")
        )
    };
    Ok((sentence, kept))
}

/// Keeps only well-formed commits: a repository name and a hexadecimal id.
fn sanitized(kept: &KeptWork, by_run: RunId, now: Timestamp) -> KeptWork {
    let commits = kept
        .commits
        .iter()
        .filter(|commit| {
            (7..=64).contains(&commit.commit.len())
                && commit.commit.chars().all(|c| c.is_ascii_hexdigit())
                && !commit.repository.is_empty()
                && commit.repository.len() <= 200
                && !commit.repository.chars().any(char::is_control)
        })
        .take(MAX_KEPT_COMMITS)
        .map(|commit| KeptCommit {
            repository: commit.repository.clone(),
            commit: commit.commit.to_ascii_lowercase(),
            files: commit.files,
        })
        .collect();
    KeptWork {
        commits,
        untracked: kept.untracked,
        by_run: Some(by_run),
        reported_at: Some(now),
    }
}

/// The lane's latest run before `before` (or exactly `only`, when given)
/// that ended because its host was lost, has no report yet, and no run has
/// committed since. Runs that failed in between, such as one whose workspace
/// could not be set up, leave it waiting for its report (#953).
async fn lost_since_commit(
    conn: &Connection,
    lane_id: LaneId,
    before: RunId,
    only: Option<RunId>,
) -> StoreResult<Option<RunId>> {
    query_opt(
        conn,
        "SELECT id FROM runs WHERE lane_id = ?1 AND id < ?2 AND (?3 IS NULL OR id = ?3)
             AND status = 'abandoned' AND error LIKE 'lease ended%' AND kept_work IS NULL
             AND id > COALESCE((SELECT MAX(id) FROM runs
                 WHERE lane_id = ?1 AND id < ?2 AND status = 'committed'), 0)
         ORDER BY id DESC LIMIT 1",
        params![lane_id.get(), before.get(), only.map(RunId::get)],
        |row| Cols(row).id::<RunId>(0),
    )
    .await
}

impl HubDb {
    /// The lane's run before `before` when it ended because its host was
    /// lost and nobody has reported what it left: the run a new assignment
    /// asks its runner to recover (#953).
    pub async fn unreported_lost_run(
        &self,
        lane_id: LaneId,
        before: RunId,
    ) -> StoreResult<Option<RunId>> {
        lost_since_commit(&self.db.reader()?, lane_id, before, None).await
    }

    /// Records what `run`, active on the lease, kept of the work `lost_run`
    /// left when its host was lost (#953). The first report of a streak of
    /// host losses that kept commits is told to the task's lead. Returns
    /// whether it was recorded: `false` when `lost_run` is not an unreported
    /// host loss of the same lane, such as a repeated report.
    pub async fn record_kept_work(
        &self,
        lease: &Lease,
        run: RunId,
        lost_run: RunId,
        kept: &KeptWork,
        now: Timestamp,
    ) -> StoreResult<bool> {
        let tx = self.db.begin().await?;
        let conn = tx.conn();
        check_lease(conn, lease).await?;
        let active = query_opt(
            conn,
            "SELECT 1 FROM runs WHERE id = ?1 AND lane_id = ?2 AND status = 'active'",
            params![run.get(), lease.lane_id.get()],
            |_| Ok(()),
        )
        .await?;
        if active.is_none() {
            return Err(StoreError::Invalid(format!(
                "run {run} is not active on lane {}",
                lease.lane_id
            )));
        }
        if lost_since_commit(conn, lease.lane_id, run, Some(lost_run))
            .await?
            .is_none()
        {
            tx.rollback().await?;
            return Ok(false);
        }
        // The streak of host losses that ends with the lost run.
        let streak = streak(conn, lease.lane_id, Some(RunId::from(lost_run.get() + 1))).await?;
        let kept = sanitized(kept, run, now);
        let text = serde_json::to_string(&kept)
            .map_err(|error| StoreError::Invalid(format!("kept work: {error}")))?;
        exec(
            conn,
            "UPDATE runs SET kept_work = ?1 WHERE id = ?2",
            params![text, lost_run.get()],
        )
        .await?;
        let told = streak.iter().any(|(id, earlier)| {
            *id != lost_run && earlier.as_ref().is_some_and(|k| !k.commits.is_empty())
        });
        if !kept.commits.is_empty()
            && !told
            && let Some(task) = task_of_lane(conn, lease.lane_id).await?
        {
            let reason = format!(
                "Run {lost_run} of {} ended because its host was lost. The next run on that host \
                 {} before it started, and the task goes on from there",
                task.id,
                kept.describe()
            );
            let payload = json!({
                "task_id": task.id,
                "task": task.id.to_string(),
                "title": task.title,
                "status": task.status,
                "reason": reason,
                "host_lost_run": lost_run,
                "kept_work": kept,
            });
            let key = format!("host-loss-kept:{}:{lost_run}", task.id.get());
            tell_lead(conn, &task, key, payload, now).await?;
        }
        tx.commit().await?;
        Ok(true)
    }

    /// What was kept of each of the lane's host-lost runs that has a report.
    pub async fn lane_kept_work(&self, lane_id: LaneId) -> StoreResult<HashMap<RunId, KeptWork>> {
        let rows = query_all(
            &self.db.reader()?,
            "SELECT id, kept_work FROM runs WHERE lane_id = ?1 AND kept_work IS NOT NULL",
            params![lane_id.get()],
            |row| {
                let c = Cols(row);
                Ok((c.id::<RunId>(0)?, c.opt_text(1)?))
            },
        )
        .await?;
        Ok(rows
            .into_iter()
            .filter_map(|(run, text)| decode(text.as_deref()).map(|kept| (run, kept)))
            .collect())
    }

    /// When the lane may run again, while repeated host losses hold it back
    /// (#953); `None` otherwise.
    pub async fn host_loss_retry_after(&self, lane_id: LaneId) -> StoreResult<Option<Timestamp>> {
        let now = self.now();
        let conn = self.db.reader()?;
        if lease_endings(&conn, lane_id).await? < HOST_LOSS_BACKOFF_FROM {
            return Ok(None);
        }
        let until = query_opt(
            &conn,
            "SELECT backoff_until FROM lanes WHERE id = ?1 AND backoff_until > ?2",
            params![lane_id.get(), now.as_millis()],
            |row| Cols(row).ts(0),
        )
        .await?;
        Ok(until)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_backoff_starts_at_the_second_loss_and_doubles_up_to_its_cap() {
        assert_eq!(host_loss_backoff(0), None);
        assert_eq!(host_loss_backoff(1), None);
        assert_eq!(host_loss_backoff(2), Some(Duration::from_secs(30)));
        assert_eq!(host_loss_backoff(3), Some(Duration::from_secs(60)));
        assert_eq!(host_loss_backoff(4), Some(Duration::from_secs(120)));
        assert_eq!(host_loss_backoff(7), Some(HOST_LOSS_BACKOFF_MAX));
        assert_eq!(host_loss_backoff(i64::MAX), Some(HOST_LOSS_BACKOFF_MAX));
    }

    #[test]
    fn a_report_keeps_only_well_formed_commits() {
        let commit = |repository: &str, commit: &str| KeptCommit {
            repository: repository.to_owned(),
            commit: commit.to_owned(),
            files: 2,
        };
        let kept = KeptWork {
            commits: vec![
                commit("app", "ABCDEF0123456789"),
                commit("app", "not hex at all"),
                commit("", "abcdef0"),
                commit("bad\nname", "abcdef0"),
            ],
            untracked: 1,
            by_run: Some(RunId::from(99)),
            reported_at: None,
        };
        let kept = sanitized(&kept, RunId::from(5), Timestamp::from_millis(7));
        assert_eq!(kept.commits, vec![commit("app", "abcdef0123456789")]);
        assert_eq!(kept.by_run, Some(RunId::from(5)));
        assert_eq!(kept.reported_at, Some(Timestamp::from_millis(7)));
        assert_eq!(kept.untracked, 1);
    }
}
