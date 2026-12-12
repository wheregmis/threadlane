//! The lead's task housekeeping (#914): which ended tasks a cleanup picks,
//! what deleting a task would leave behind, and the deletion itself. Only a
//! task that has ended and that nothing runs on is ever archived or deleted
//! here: no active run and no lease on its lane.

use threadlane_core::ids::{ProjectId, TaskId};
use threadlane_core::model::TaskStatus;
use threadlane_core::store::StoreResult;
use threadlane_core::time::Timestamp;
use threadlane_core::workspace::WorkspaceRemoval;

use crate::HubDb;
use crate::db::{exec, query_all, query_one, query_opt};
use crate::deletion::preserve_floors;
use crate::pruning::{
    CandidateTask, IDLE_TERMINAL_SQL, NO_ACTIVE_DEPENDENTS_SQL, TaskPruningReport,
    decode_candidate, prune_one,
};
use crate::row::{Cols, opt_ts, params};
use crate::task_archive::FINISHED_SQL;

/// Which ended tasks a cleanup picks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskCleanupFilter {
    /// The ended statuses to pick; empty picks done, failed and cancelled.
    pub statuses: Vec<TaskStatus>,
    /// Only tasks that finished (or were last unarchived) at or before this.
    pub finished_before: Option<Timestamp>,
    /// Whether archived tasks are picked too: a deletion takes them, an
    /// archiving has nothing to do for them.
    pub include_archived: bool,
    /// The most tasks picked, oldest first.
    pub limit: usize,
    /// Only tasks a deletion may take: none that an unfinished task waits
    /// for, and none whose parent has not ended. Checked before `limit`,
    /// so such a task takes no place.
    pub deletable_only: bool,
    /// Only these tasks, when not empty.
    pub only: Vec<TaskId>,
}

/// A task that waits for, or was started by, another and has not ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dependent {
    pub id: TaskId,
    pub status: TaskStatus,
    /// A subtask, rather than a task that waits for it.
    pub child: bool,
}

/// What a task published, from the calls performed for it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TaskPublication {
    /// Branches pushed for it.
    pub branches: Vec<String>,
    /// The repositories, by name, a branch was pushed in for it. A push
    /// recorded without its repository counts for every repository.
    pub pushed_in: Vec<String>,
    /// Whether a push was recorded without its repository.
    pub pushed_unnamed: bool,
    /// Pull requests opened for it, by URL.
    pub pull_requests: Vec<String>,
}

/// What a deletion did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TaskDeletion {
    pub deleted: Vec<TaskId>,
    /// Each task left as it was, with why.
    pub skipped: Vec<(TaskId, String)>,
    /// The deleted tasks' worktrees, for the hub to remove.
    pub workspace_removals: Vec<WorkspaceRemoval>,
}

/// When a task ended, for a cleanup: its last recorded result (a task
/// cancelled before it ran has no run to date it by) or its last run, or
/// its unarchiving, whichever is latest.
const ENDED_SQL: &str = "MAX(
    COALESCE((SELECT MAX(e.received_at) FROM events e
              WHERE e.source = 'task'
                AND (e.source_event_id = 'result:' || t.id
                     OR (e.source_event_id >= 'result:' || t.id || ':'
                         AND e.source_event_id < 'result:' || t.id || ';'))), 0),
    {FINISHED_SQL}
)";

/// [`ENDED_SQL`] with [`FINISHED_SQL`] filled in.
fn ended_sql() -> String {
    ENDED_SQL.replace("{FINISHED_SQL}", FINISHED_SQL)
}

/// The task (`t`) has no parent that has not ended: a team parent counts
/// its subtasks' records to finish.
const NO_ACTIVE_PARENT_SQL: &str = "NOT EXISTS (
        SELECT 1 FROM tasks parent
        WHERE parent.id = t.parent_task_id
          AND parent.status NOT IN ('done', 'failed', 'cancelled')
    )";

/// The ended, idle tasks of `project` `filter` picks, oldest first.
async fn candidates(
    conn: &turso::Connection,
    project: ProjectId,
    filter: &TaskCleanupFilter,
) -> StoreResult<Vec<TaskId>> {
    if filter.limit == 0 {
        return Ok(Vec::new());
    }
    let statuses: Vec<&str> = if filter.statuses.is_empty() {
        vec!["done", "failed", "cancelled"]
    } else {
        filter
            .statuses
            .iter()
            .filter(|status| status.is_terminal())
            .map(|status| status.as_str())
            .collect()
    };
    if statuses.is_empty() {
        return Ok(Vec::new());
    }
    let wanted = statuses
        .iter()
        .map(|status| format!("'{status}'"))
        .collect::<Vec<_>>()
        .join(", ");
    let deletable = if filter.deletable_only {
        format!("AND {NO_ACTIVE_DEPENDENTS_SQL} AND {NO_ACTIVE_PARENT_SQL}")
    } else {
        String::new()
    };
    let only = if filter.only.is_empty() {
        String::new()
    } else {
        format!(
            "AND t.id IN ({})",
            filter
                .only
                .iter()
                .map(|id| id.get().to_string())
                .collect::<Vec<_>>()
                .join(", ")
        )
    };
    let ended = ended_sql();
    query_all(
        conn,
        &format!(
            "SELECT t.id FROM tasks t
             WHERE t.project_id = ?1
               {only}
               AND {IDLE_TERMINAL_SQL}
               AND t.status IN ({wanted})
               AND (?2 = 1 OR t.archived_at IS NULL)
               AND (?3 IS NULL OR {ended} <= ?3)
               {deletable}
             ORDER BY {ended} ASC, t.id ASC
             LIMIT ?4"
        ),
        params![
            project.get(),
            i64::from(filter.include_archived),
            opt_ts(filter.finished_before),
            i64::try_from(filter.limit).unwrap_or(i64::MAX)
        ],
        |row| Cols(row).id(0),
    )
    .await
}

/// Why `id` cannot be deleted or archived now, if it cannot.
async fn not_idle_reason(
    conn: &turso::Connection,
    project: ProjectId,
    id: TaskId,
) -> StoreResult<Option<String>> {
    let found = query_opt(
        conn,
        &format!(
            "SELECT t.status, {IDLE_TERMINAL_SQL} FROM tasks t
             WHERE t.id = ?1 AND t.project_id = ?2"
        ),
        params![id.get(), project.get()],
        |row| Ok((Cols(row).text(0)?, Cols(row).bool(1)?)),
    )
    .await?;
    Ok(match found {
        None => Some("no such task in this project".to_owned()),
        Some((status, _)) if !matches!(status.as_str(), "done" | "failed" | "cancelled") => {
            Some(format!("it is {status}, not ended"))
        }
        Some((_, false)) => Some("a run or a lease is still active on its lane".to_owned()),
        Some(_) => None,
    })
}

impl HubDb {
    /// Why the task cannot be archived or deleted now: it is not in
    /// `project`, has not ended, or something still runs on it. `None`
    /// when it can.
    pub async fn task_not_idle_reason(
        &self,
        project: ProjectId,
        id: TaskId,
    ) -> StoreResult<Option<String>> {
        let conn = self.db.reader()?;
        not_idle_reason(&conn, project, id).await
    }

    /// Archives the project's task `id` if it has ended and nothing runs
    /// on it, checked in the same statement that archives it, so a lease
    /// granted meanwhile keeps it out. Why it was not archived, otherwise.
    pub async fn archive_idle_task(
        &self,
        project: ProjectId,
        id: TaskId,
        now: Timestamp,
    ) -> StoreResult<Option<String>> {
        let tx = self.db.begin().await?;
        let conn = tx.conn();
        let changed = exec(
            conn,
            &format!(
                "UPDATE tasks SET archived_at = ?1
                 WHERE id IN (SELECT t.id FROM tasks t
                     WHERE t.id = ?2 AND t.project_id = ?3 AND t.archived_at IS NULL
                       AND {IDLE_TERMINAL_SQL})"
            ),
            params![now.as_millis(), id.get(), project.get()],
        )
        .await?;
        if changed == 0 {
            let reason = match not_idle_reason(conn, project, id).await? {
                Some(reason) => reason,
                None => "it is already archived".to_owned(),
            };
            tx.rollback().await?;
            return Ok(Some(reason));
        }
        tx.commit().await?;
        Ok(None)
    }

    /// The ended, idle tasks of `project` a cleanup picks, oldest first.
    pub async fn cleanup_candidates(
        &self,
        project: ProjectId,
        filter: &TaskCleanupFilter,
    ) -> StoreResult<Vec<TaskId>> {
        let conn = self.db.reader()?;
        candidates(&conn, project, filter).await
    }

    /// The parent of task `id` that has not ended, if it has one: deleting
    /// `id` would take a record that parent still counts on to finish.
    pub async fn active_parent(&self, id: TaskId) -> StoreResult<Option<(TaskId, TaskStatus)>> {
        let conn = self.db.reader()?;
        query_opt(
            &conn,
            "SELECT p.id, p.status FROM tasks t JOIN tasks p ON p.id = t.parent_task_id
             WHERE t.id = ?1 AND p.status NOT IN ('done', 'failed', 'cancelled')",
            params![id.get()],
            |row| {
                let c = Cols(row);
                let status = c.text(1)?;
                Ok((
                    c.id(0)?,
                    status.parse().map_err(|_| {
                        threadlane_core::store::StoreError::Corrupt(format!(
                            "invalid task status {status}"
                        ))
                    })?,
                ))
            },
        )
        .await
    }

    /// The tasks that have not ended and wait for `id` or are its subtasks.
    pub async fn task_dependents(&self, id: TaskId) -> StoreResult<Vec<Dependent>> {
        let conn = self.db.reader()?;
        query_all(
            &conn,
            "SELECT t.id, t.status, 0 FROM task_dependencies d JOIN tasks t ON t.id = d.task_id
                 WHERE d.depends_on = ?1 AND t.status NOT IN ('done', 'failed', 'cancelled')
             UNION
             SELECT t.id, t.status, 1 FROM tasks t
                 WHERE t.parent_task_id = ?1 AND t.status NOT IN ('done', 'failed', 'cancelled')
             ORDER BY 1",
            params![id.get()],
            |row| {
                let c = Cols(row);
                let status = c.text(1)?;
                Ok(Dependent {
                    id: c.id(0)?,
                    status: status.parse().map_err(|_| {
                        threadlane_core::store::StoreError::Corrupt(format!(
                            "invalid task status {status}"
                        ))
                    })?,
                    child: c.bool(2)?,
                })
            },
        )
        .await
    }

    /// The branches and pull requests the calls performed for task `id`
    /// published.
    pub async fn task_publication(&self, id: TaskId) -> StoreResult<TaskPublication> {
        let conn = self.db.reader()?;
        let outcomes: Vec<serde_json::Value> = query_all(
            &conn,
            "SELECT d.outcome FROM decisions d JOIN tasks t ON t.lane_id = d.lane_id
             WHERE t.id = ?1 AND d.outcome IS NOT NULL ORDER BY d.id",
            params![id.get()],
            |row| Cols(row).json(0),
        )
        .await?;
        let mut publication = TaskPublication::default();
        for outcome in outcomes
            .iter()
            .filter(|outcome| outcome["performed"] == true)
        {
            if outcome["branch"].is_string() {
                match outcome["repository"].as_str() {
                    Some(name) if !publication.pushed_in.iter().any(|known| known == name) => {
                        publication.pushed_in.push(name.to_owned());
                    }
                    Some(_) => {}
                    None => publication.pushed_unnamed = true,
                }
            }
            for (key, list) in [
                ("branch", &mut publication.branches),
                ("pull_request", &mut publication.pull_requests),
            ] {
                if let Some(value) = outcome[key].as_str()
                    && !list.iter().any(|known| known == value)
                {
                    list.push(value.to_owned());
                }
            }
        }
        Ok(publication)
    }

    /// The pull requests of `project` a performed call merged or closed,
    /// as (repository name, number).
    pub async fn ended_pull_requests(&self, project: ProjectId) -> StoreResult<Vec<(String, u64)>> {
        let conn = self.db.reader()?;
        let calls: Vec<(serde_json::Value, serde_json::Value)> = query_all(
            &conn,
            "SELECT arguments, outcome FROM decisions
             WHERE project_id = ?1 AND tool IN ('merge', 'close_pull_request')
               AND outcome IS NOT NULL",
            params![project.get()],
            |row| Ok((Cols(row).json(0)?, Cols(row).json(1)?)),
        )
        .await?;
        let mut ended = Vec::new();
        for (arguments, _) in calls
            .iter()
            .filter(|(_, outcome)| outcome["performed"] == true)
        {
            let one = [arguments.clone()];
            let pulls = arguments["pulls"]
                .as_array()
                .map_or(&one[..], Vec::as_slice);
            for pull in pulls {
                let repository = pull["repository"]
                    .as_str()
                    .or_else(|| arguments["repository"].as_str());
                if let (Some(repository), Some(number)) = (repository, pull["number"].as_u64()) {
                    ended.push((repository.to_owned(), number));
                }
            }
        }
        Ok(ended)
    }

    /// Deletes the tasks named that have ended in `project` with nothing
    /// running on them, no unfinished task waiting for them and no parent
    /// that has not ended, with their lanes, sessions, runs, events and
    /// decisions, as pruning does. With `cleanup`, a task must also still
    /// match it, checked in the same transaction. Every other task is
    /// skipped, with why. Returns the deleted tasks' worktrees for the hub
    /// to remove.
    pub async fn delete_ended_tasks(
        &self,
        project: ProjectId,
        ids: &[TaskId],
        cleanup: Option<&TaskCleanupFilter>,
    ) -> StoreResult<TaskDeletion> {
        let tx = self.db.begin().await?;
        let conn = tx.conn();
        let mut deletion = TaskDeletion::default();
        let mut to_delete: Vec<CandidateTask> = Vec::new();
        let matching = match cleanup {
            Some(filter) if !ids.is_empty() => Some(
                candidates(
                    conn,
                    project,
                    &TaskCleanupFilter {
                        limit: ids.len(),
                        deletable_only: false,
                        only: ids.to_vec(),
                        ..filter.clone()
                    },
                )
                .await?,
            ),
            _ => None,
        };
        for &id in ids {
            if deletion.deleted.contains(&id) || to_delete.iter().any(|task| task.id == id) {
                continue;
            }
            if let Some(reason) = not_idle_reason(conn, project, id).await? {
                deletion.skipped.push((id, reason));
                continue;
            }
            let waiting = query_one(
                conn,
                &format!(
                    "SELECT COUNT(*) FROM tasks t WHERE t.id = ?1 AND NOT ({NO_ACTIVE_DEPENDENTS_SQL})"
                ),
                params![id.get()],
                |row| Cols(row).i64(0),
            )
            .await?;
            if waiting > 0 {
                deletion.skipped.push((
                    id,
                    "a task that has not ended waits for it or is its subtask".to_owned(),
                ));
                continue;
            }
            let parent = query_opt(
                conn,
                &format!("SELECT t.parent_task_id FROM tasks t WHERE t.id = ?1 AND NOT ({NO_ACTIVE_PARENT_SQL})"),
                params![id.get()],
                |row| Cols(row).id::<TaskId>(0),
            )
            .await?;
            if let Some(parent) = parent {
                deletion.skipped.push((
                    id,
                    format!("its parent {parent} has not ended and counts it to finish"),
                ));
                continue;
            }
            if matching
                .as_ref()
                .is_some_and(|matching| !matching.contains(&id))
            {
                deletion
                    .skipped
                    .push((id, "it no longer matches the cleanup".to_owned()));
                continue;
            }
            let task = query_one(
                conn,
                "SELECT t.id, t.project_id, t.lane_id, t.repositories FROM tasks t WHERE t.id = ?1",
                params![id.get()],
                decode_candidate,
            )
            .await?;
            to_delete.push(task);
        }
        if !to_delete.is_empty() {
            preserve_floors(conn).await?;
            let mut report = TaskPruningReport::default();
            for task in &to_delete {
                prune_one(conn, task, &mut report).await?;
                deletion.deleted.push(task.id);
            }
            deletion.workspace_removals = report.workspace_removals;
        }
        tx.commit().await?;
        Ok(deletion)
    }
}
