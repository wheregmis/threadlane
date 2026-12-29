//! Version retention: a space-wide count of how many versions each memory
//! file keeps (notes, skills, instructions and indexes, which Dreaming and
//! agents may rewrite many times a day), and how many runs of each routine
//! keep their full transcript. Older ones beyond that count are pruned in
//! bounded batches.
//!
//! Pruning never removes what the hub still reads:
//!
//! - a file's current version, and a deleted file's last content, so it can
//!   be restored;
//! - anything written in the last [`MIN_VERSION_AGE`];
//! - versions written by a run that is still going, by a run of a task that
//!   has not finished (and the version just before the first of those,
//!   which the task's memory changes are compared with), or by the project's
//!   latest committed dream (the "Last dream" summary);
//! - versions a dreaming project has not reviewed yet.
//!
//! A pruned routine run keeps its row, its timer event, the task links in
//! its history and its usage: only its transcript (journal entries other than
//! the `finished` one, which carries usage) and tool calls other than
//! `create_task` go. Pruning deletes no task, run or memory file, so it never
//! leaves a note pointing at a task that no longer exists.

use std::collections::{BTreeSet, HashMap};
use std::time::Duration;

use serde_json::json;
use threadlane_core::store::{StoreError, StoreResult};
use threadlane_core::time::Timestamp;
use turso::Connection;

use crate::HubDb;
use crate::db::{exec, query_all, query_one};
use crate::deletion::preserve_floors;
use crate::row::{Cols, params};

/// How many versions each item keeps when the space has not chosen. A skill
/// edited by hand stays whole for months, and a note Dreaming rewrites a few
/// times a day still keeps about a week of history to look back on or roll
/// back to.
pub const DEFAULT_KEEP_VERSIONS: u32 = 20;

/// The most versions per item the setting accepts.
pub const MAX_KEEP_VERSIONS: u32 = 10_000;

/// Nothing written more recently than this is pruned, whatever the count, so
/// a burst of rewrites can still be looked at and rolled back the next day.
pub const MIN_VERSION_AGE: Duration = Duration::from_secs(24 * 60 * 60);

/// What one version pruning pass removed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct VersionPruningReport {
    /// Old versions of memory files (notes, skills, instructions, indexes).
    pub removed_versions: usize,
    /// Routine runs whose transcript and tool calls were trimmed.
    pub trimmed_routine_runs: usize,
    /// Journal entries removed from those runs.
    pub removed_journal_rows: usize,
    /// Tool calls removed from those runs.
    pub removed_tool_calls: usize,
}

impl VersionPruningReport {
    /// Whether the pass removed anything.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

const TERMINAL: &str = "('done', 'failed', 'cancelled')";

/// Runs whose writes are kept: runs still going, and every attempt at each
/// project's latest committed dream.
async fn protected_runs(conn: &Connection) -> StoreResult<Vec<i64>> {
    query_all(
        conn,
        "SELECT id FROM runs WHERE status = 'active'
         UNION
         SELECT attempt.run_id FROM run_events attempt
         JOIN run_events dream ON dream.event_id = attempt.event_id
         WHERE dream.run_id IN (
             SELECT MAX(r.id) FROM runs r JOIN lanes l ON l.id = r.lane_id
             WHERE l.kind = 'lead' AND r.status = 'committed' AND EXISTS (
                 SELECT 1 FROM run_events re JOIN events e ON e.id = re.event_id
                 WHERE re.run_id = r.id AND e.kind = 'dream' AND e.source = 'timer'
                   AND e.trust = 'system')
             GROUP BY l.project_id)",
        (),
        |row| Cols(row).i64(0),
    )
    .await
}

/// The ids of at most `limit` memory versions that may be pruned.
async fn prunable_versions(
    conn: &Connection,
    keep: u32,
    before: Timestamp,
    protected: &[i64],
    limit: i64,
) -> StoreResult<Vec<i64>> {
    query_all(
        conn,
        &format!(
            "SELECT v.id FROM memory_versions v JOIN memory_files f ON f.path = v.path
             WHERE v.version <= f.version - ?1
               AND v.written_at < ?2
               -- A deleted file keeps the content it can be restored to.
               AND NOT (f.deleted = 1 AND v.version = (
                   SELECT MAX(k.version) FROM memory_versions k
                   WHERE k.path = v.path AND k.deleted = 0))
               AND (v.written_by_run IS NULL
                    OR v.written_by_run NOT IN (SELECT value FROM json_each(?3)))
               -- An unfinished task's changes are compared with the version
               -- before its first write.
               AND NOT EXISTS (
                   SELECT 1 FROM memory_versions w
                   JOIN runs r ON r.id = w.written_by_run
                   JOIN lanes l ON l.id = r.lane_id
                   JOIN tasks t ON t.id = l.task_id
                   WHERE w.path = v.path AND w.version <= v.version + 1
                     AND t.status NOT IN {TERMINAL})
               -- Not yet reviewed by a project that dreams.
               AND NOT EXISTS (
                   SELECT 1 FROM dream_batches b
                   JOIN timers dm ON dm.project_id = b.project_id
                       AND dm.category = 'dreaming' AND dm.status = 'active'
                   WHERE v.id > b.memory_id
                     AND v.path GLOB 'projects/' || b.project_id || '/*')
             ORDER BY v.id LIMIT ?4"
        ),
        params![
            i64::from(keep),
            before.as_millis(),
            json!(protected).to_string(),
            limit
        ],
        |row| Cols(row).i64(0),
    )
    .await
}

/// The ids of at most `limit` routine runs whose transcript may be trimmed:
/// ended lead runs fired by a routine, older than `before`, beyond the newest
/// `keep` runs of their routine, not a dream, not waiting for a dreaming
/// project's review, and with something left to trim.
async fn trimmable_routine_runs(
    conn: &Connection,
    keep: u32,
    before: Timestamp,
    limit: usize,
) -> StoreResult<Vec<i64>> {
    // One pass over the routine runs, newest first; ranking per routine in
    // Rust keeps the SQL free of a correlated count per run.
    let runs: Vec<(i64, i64, Option<i64>)> = query_all(
        conn,
        "SELECT r.id, MIN(json_extract(e.payload, '$.timer_id')),
                COALESCE(r.ended_at, r.started_at)
         FROM runs r
         JOIN lanes l ON l.id = r.lane_id AND l.kind = 'lead'
         JOIN run_events re ON re.run_id = r.id
         JOIN events e ON e.id = re.event_id
         WHERE e.source = 'timer' AND e.kind = 'timer_fired'
           AND json_type(e.payload, '$.timer_id') = 'integer'
         GROUP BY r.id
         ORDER BY r.id DESC",
        (),
        |row| {
            let c = Cols(row);
            Ok((c.i64(0)?, c.i64(1)?, c.opt_i64(2)?))
        },
    )
    .await?;
    let mut seen: HashMap<i64, u32> = HashMap::new();
    let old: Vec<i64> = runs
        .into_iter()
        .filter(|(_, timer, at)| {
            let rank = seen.entry(*timer).or_default();
            *rank += 1;
            *rank > keep && at.is_some_and(|at| at < before.as_millis())
        })
        .map(|(run, _, _)| run)
        .collect();
    if old.is_empty() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for chunk in old.chunks(500) {
        out.extend(
            query_all(
                conn,
                "SELECT r.id FROM runs r JOIN lanes l ON l.id = r.lane_id
                 WHERE r.id IN (SELECT value FROM json_each(?1))
                   AND r.status != 'active'
                   AND NOT EXISTS (
                       SELECT 1 FROM run_events re JOIN events e ON e.id = re.event_id
                       WHERE re.run_id = r.id AND e.kind = 'dream')
                   AND NOT EXISTS (
                       SELECT 1 FROM dream_items di
                       JOIN timers dm ON dm.project_id = di.project_id
                           AND dm.category = 'dreaming' AND dm.status = 'active'
                       WHERE di.project_id = l.project_id AND di.kind = 'run'
                         AND di.item_id = r.id AND di.last_review = 0)
                   AND (EXISTS (
                           SELECT 1 FROM journal j WHERE j.run_id = r.id
                             AND COALESCE(json_extract(j.entry, '$.type'), '') != 'finished')
                        OR EXISTS (
                           SELECT 1 FROM tool_calls c WHERE c.run_id = r.id
                             AND c.tool != 'create_task'))
                 ORDER BY r.id",
                params![json!(chunk).to_string()],
                |row| Cols(row).i64(0),
            )
            .await?,
        );
        if out.len() >= limit {
            out.truncate(limit);
            break;
        }
    }
    Ok(out)
}

async fn count(conn: &Connection, sql: &str, ids: &str) -> StoreResult<usize> {
    let n = query_one(conn, sql, params![ids], |row| Cols(row).i64(0)).await?;
    Ok(usize::try_from(n).unwrap_or_default())
}

impl HubDb {
    /// How many versions each memory file, and how many runs each routine,
    /// keep in full; `0` keeps everything.
    pub async fn keep_versions(&self) -> StoreResult<u32> {
        let conn = self.db.reader()?;
        query_one(
            &conn,
            "SELECT keep_versions FROM space WHERE id = 1",
            (),
            |row| {
                let keep = Cols(row).i64(0)?;
                u32::try_from(keep)
                    .map_err(|_| StoreError::Corrupt(format!("invalid keep_versions {keep}")))
            },
        )
        .await
    }

    /// Sets how many versions each item keeps; `0` keeps everything. What
    /// was already pruned stays pruned.
    pub async fn set_keep_versions(&self, keep: u32) -> StoreResult<()> {
        if keep > MAX_KEEP_VERSIONS {
            return Err(StoreError::Invalid(format!(
                "keep at most {MAX_KEEP_VERSIONS} versions"
            )));
        }
        let tx = self.db.begin().await?;
        exec(
            tx.conn(),
            "UPDATE space SET keep_versions = ?1 WHERE id = 1",
            params![i64::from(keep)],
        )
        .await?;
        tx.commit().await
    }

    /// Prunes at most `batch` old memory versions and trims at most `batch`
    /// old routine runs under the space's setting, in one transaction. Call
    /// again while it removes a full batch.
    pub async fn prune_versions_batch(
        &self,
        now: Timestamp,
        batch: usize,
    ) -> StoreResult<VersionPruningReport> {
        let mut report = VersionPruningReport::default();
        let keep = self.keep_versions().await?;
        if keep == 0 || batch == 0 {
            return Ok(report);
        }
        let before = now - MIN_VERSION_AGE;
        let limit = i64::try_from(batch).unwrap_or(i64::MAX);
        let tx = self.db.begin().await?;
        let conn = tx.conn();
        let protected = protected_runs(conn).await?;
        let versions = prunable_versions(conn, keep, before, &protected, limit).await?;
        let runs = trimmable_routine_runs(conn, keep, before, batch).await?;
        if versions.is_empty() && runs.is_empty() {
            tx.commit().await?;
            return Ok(report);
        }
        // Ids are never handed out again after a deletion.
        preserve_floors(conn).await?;
        if !versions.is_empty() {
            let ids = json!(versions).to_string();
            let removed = exec(
                conn,
                "DELETE FROM memory_versions WHERE id IN (SELECT value FROM json_each(?1))",
                params![ids],
            )
            .await?;
            report.removed_versions = usize::try_from(removed).unwrap_or_default();
        }
        if !runs.is_empty() {
            let ids = json!(runs).to_string();
            report.trimmed_routine_runs = runs.iter().collect::<BTreeSet<_>>().len();
            report.removed_journal_rows = count(
                conn,
                "SELECT COUNT(*) FROM journal WHERE run_id IN (SELECT value FROM json_each(?1))
                   AND COALESCE(json_extract(entry, '$.type'), '') != 'finished'",
                &ids,
            )
            .await?;
            report.removed_tool_calls = count(
                conn,
                "SELECT COUNT(*) FROM tool_calls WHERE run_id IN (SELECT value FROM json_each(?1))
                   AND tool != 'create_task'",
                &ids,
            )
            .await?;
            exec(
                conn,
                "DELETE FROM journal WHERE run_id IN (SELECT value FROM json_each(?1))
                   AND COALESCE(json_extract(entry, '$.type'), '') != 'finished'",
                params![ids.clone()],
            )
            .await?;
            exec(
                conn,
                "DELETE FROM tool_calls WHERE run_id IN (SELECT value FROM json_each(?1))
                   AND tool != 'create_task'",
                params![ids],
            )
            .await?;
        }
        tx.commit().await?;
        Ok(report)
    }
}

#[cfg(test)]
mod tests;
