//! Archiving finished tasks: a space-wide setting archives done, cancelled
//! and failed tasks some days after they finished. Archiving only marks the
//! task, so it leaves the board and task lists while staying searchable and
//! viewable; nothing is deleted. It is independent of worktree cleanup and
//! of task pruning.

use threadlane_core::ids::TaskId;
use threadlane_core::model::Task;
use threadlane_core::store::{StoreError, StoreResult, TaskStore};
use threadlane_core::time::Timestamp;

use crate::HubDb;
use crate::db::{exec, query_one};
use crate::row::{Cols, params};

/// How many days after finishing a task is archived when the space has not
/// chosen: long enough to review the week's work on the board.
pub const DEFAULT_ARCHIVE_FINISHED_DAYS: u32 = 30;

/// The longest setting accepted, about ten years.
pub const MAX_ARCHIVE_FINISHED_DAYS: u32 = 3650;

/// When a task last finished or was unarchived: its last run's end, or its
/// creation when it never ran, and never before it was last unarchived.
pub(crate) const FINISHED_SQL: &str = "MAX(
    COALESCE(
        (SELECT MAX(COALESCE(r.ended_at, r.started_at)) FROM runs r WHERE r.lane_id = t.lane_id),
        t.created_at
    ),
    COALESCE(t.unarchived_at, 0)
)";

impl HubDb {
    /// Days after which finished tasks are archived; `0` means never.
    pub async fn archive_finished_days(&self) -> StoreResult<u32> {
        let conn = self.db.reader()?;
        query_one(
            &conn,
            "SELECT archive_finished_days FROM space WHERE id = 1",
            (),
            |row| {
                let days = Cols(row).i64(0)?;
                u32::try_from(days).map_err(|_| {
                    StoreError::Corrupt(format!("invalid archive_finished_days {days}"))
                })
            },
        )
        .await
    }

    /// Sets the days after which finished tasks are archived; `0` turns
    /// archiving off. Tasks already archived stay archived.
    pub async fn set_archive_finished_days(&self, days: u32) -> StoreResult<()> {
        if days > MAX_ARCHIVE_FINISHED_DAYS {
            return Err(StoreError::Invalid(format!(
                "archive after at most {MAX_ARCHIVE_FINISHED_DAYS} days"
            )));
        }
        let tx = self.db.begin().await?;
        exec(
            tx.conn(),
            "UPDATE space SET archive_finished_days = ?1 WHERE id = 1",
            params![i64::from(days)],
        )
        .await?;
        tx.commit().await
    }

    /// Archives finished tasks that finished (or were unarchived) before
    /// `before`, at most `limit` of them, oldest first. Returns how many.
    pub async fn archive_finished_tasks(
        &self,
        before: Timestamp,
        now: Timestamp,
        limit: usize,
    ) -> StoreResult<usize> {
        if limit == 0 {
            return Ok(0);
        }
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let tx = self.db.begin().await?;
        let archived = exec(
            tx.conn(),
            &format!(
                "UPDATE tasks SET archived_at = ?1 WHERE id IN (
                        SELECT t.id FROM tasks t
                        WHERE t.status IN ('done', 'failed', 'cancelled')
                          AND t.archived_at IS NULL
                          AND {FINISHED_SQL} < ?2
                        ORDER BY {FINISHED_SQL} ASC, t.id ASC
                        LIMIT ?3
                    )"
            ),
            params![now.as_millis(), before.as_millis(), limit],
        )
        .await?;
        tx.commit().await?;
        Ok(usize::try_from(archived).unwrap_or(usize::MAX))
    }

    /// Archives a finished task now, or unarchives it. Unarchiving restarts
    /// its clock, so the next pass does not archive it again at once.
    /// Setting the state it already has changes nothing.
    ///
    /// # Errors
    ///
    /// [`StoreError::NotFound`] for an unknown task, and
    /// [`StoreError::Conflict`] when archiving a task that has not finished.
    pub async fn set_task_archived(
        &self,
        id: TaskId,
        archived: bool,
        now: Timestamp,
    ) -> StoreResult<Task> {
        let task = self
            .task(id)
            .await?
            .ok_or_else(|| StoreError::not_found("task", id))?;
        if archived == task.is_archived() {
            return Ok(task);
        }
        let tx = self.db.begin().await?;
        if archived {
            // Checked again in SQL, so a task reopened meanwhile is not archived.
            let changed = exec(
                tx.conn(),
                "UPDATE tasks SET archived_at = ?1
                 WHERE id = ?2 AND status IN ('done', 'failed', 'cancelled')",
                params![now.as_millis(), id.get()],
            )
            .await?;
            if changed == 0 {
                tx.rollback().await?;
                return Err(StoreError::Conflict(format!(
                    "task {id} has not finished, so it cannot be archived"
                )));
            }
        } else {
            exec(
                tx.conn(),
                "UPDATE tasks SET archived_at = NULL, unarchived_at = ?1 WHERE id = ?2",
                params![now.as_millis(), id.get()],
            )
            .await?;
        }
        tx.commit().await?;
        self.task(id)
            .await?
            .ok_or_else(|| StoreError::not_found("task", id))
    }
}
