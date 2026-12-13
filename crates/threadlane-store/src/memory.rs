//! [`MemoryStore`] on the hub database (Plan.md §8.3). Every write is
//! versioned with its run and keyed on its call, or as yours with neither,
//! and the indexes it changes are rewritten in the same transaction.

use async_trait::async_trait;
use threadlane_core::ids::{ProjectId, RunId, TaskId};
use threadlane_core::memory::{
    INDEX_FILE, check, index_for, not_an_index, progress_path, render_index,
};
use threadlane_core::model::{MemoryAuthor, MemoryFile};
use threadlane_core::store::{MemoryStore, StoreError, StoreResult};
use threadlane_core::time::Timestamp;
use turso::{Connection, Row, Value};

use crate::HubDb;
use crate::db::{exec, query_all, query_one, query_opt};
use crate::inbox::check_lease;
use crate::row::{Cols, opt_raw, params};

/// Who a version is written by: a run and its call, or you, with neither.
#[derive(Debug, Clone, Copy)]
struct Stamp<'a> {
    run: Option<RunId>,
    call: Option<&'a str>,
    at: Timestamp,
}

impl<'a> From<&'a MemoryAuthor> for Stamp<'a> {
    fn from(by: &'a MemoryAuthor) -> Self {
        Self {
            run: Some(by.run_id),
            call: Some(&by.call_key),
            at: by.at,
        }
    }
}

impl Stamp<'_> {
    /// You, at `at`.
    fn owner(at: Timestamp) -> Self {
        Self {
            run: None,
            call: None,
            at,
        }
    }
}

const VERSION_FIELDS: &str =
    "v.id, v.path, v.content, v.version, v.written_by_run, v.deleted, v.written_at";

fn decode_file(row: &Row) -> StoreResult<MemoryFile> {
    let c = Cols(row);
    Ok(MemoryFile {
        id: c.id(0)?,
        path: c.text(1)?,
        content: c.text(2)?,
        version: c.i64(3)?,
        written_by_run: c.opt_id(4)?,
        deleted: c.bool(5)?,
        written_at: c.ts(6)?,
    })
}

/// Rejects paths that could escape the memory root or are not canonical.
fn validate_path(path: &str) -> StoreResult<()> {
    let bad = path.is_empty()
        || path.starts_with('/')
        || path.ends_with('/')
        || path.contains('\\')
        || path
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == "..");
    if bad {
        return Err(StoreError::Invalid(format!("memory path {path:?}")));
    }
    Ok(())
}

/// [`check`] as a store error.
fn checked(path: &str, content: &str) -> StoreResult<()> {
    validate_path(path)?;
    check(path, content).map_err(StoreError::Invalid)
}

/// [`not_an_index`] as a store error.
fn unindexed(path: &str) -> StoreResult<()> {
    validate_path(path)?;
    not_an_index(path).map_err(StoreError::Invalid)
}

pub(crate) async fn live_in(conn: &Connection, path: &str) -> StoreResult<Option<MemoryFile>> {
    query_opt(
        conn,
        &format!(
            "SELECT {VERSION_FIELDS} FROM memory_files f
             JOIN memory_versions v ON v.path = f.path AND v.version = f.version
             WHERE f.path = ?1 AND f.deleted = 0"
        ),
        params![path],
        decode_file,
    )
    .await
}

async fn list_in(conn: &Connection, prefix: &str) -> StoreResult<Vec<MemoryFile>> {
    query_all(
        conn,
        &format!(
            "SELECT {VERSION_FIELDS} FROM memory_files f
             JOIN memory_versions v ON v.path = f.path AND v.version = f.version
             WHERE f.deleted = 0 AND substr(f.path, 1, length(?1)) = ?1
             ORDER BY f.path"
        ),
        params![prefix],
        decode_file,
    )
    .await
}

/// The live file at `path`, or not found.
async fn existing_in(conn: &Connection, path: &str) -> StoreResult<MemoryFile> {
    live_in(conn, path)
        .await?
        .ok_or_else(|| StoreError::not_found("memory file", path))
}

/// What an earlier change with the same key wrote at `path`, if one did.
async fn replayed_in(
    conn: &Connection,
    by: &MemoryAuthor,
    path: &str,
) -> StoreResult<Option<MemoryFile>> {
    query_opt(
        conn,
        &format!(
            "SELECT {VERSION_FIELDS} FROM memory_versions v
             WHERE v.written_by_call = ?1 AND v.path = ?2 ORDER BY v.version DESC LIMIT 1"
        ),
        params![by.call_key.as_str(), path],
        decode_file,
    )
    .await
}

async fn check_version(conn: &Connection, by: &MemoryAuthor, path: &str) -> StoreResult<()> {
    if let Some(expected) = by.expected_version {
        let observed = query_opt(
            conn,
            "SELECT version FROM memory_files WHERE path = ?1 AND deleted = 0",
            params![path],
            |row| Cols(row).i64(0),
        )
        .await?
        .unwrap_or(0);
        if observed != expected {
            return Err(StoreError::Conflict(format!(
                "{path} changed (expected v{expected}, found v{observed}); read it again"
            )));
        }
    }
    Ok(())
}

async fn write_version(
    conn: &Connection,
    by: Stamp<'_>,
    path: &str,
    content: &str,
    deleted: bool,
) -> StoreResult<MemoryFile> {
    let current: Option<i64> = query_opt(
        conn,
        "SELECT version FROM memory_files WHERE path = ?1",
        params![path],
        |row| Cols(row).i64(0),
    )
    .await?;
    let version = current.unwrap_or(0) + 1;
    let run = opt_raw(by.run, RunId::get);
    let call = by
        .call
        .map_or(Value::Null, |call| Value::Text(call.to_owned()));
    let at = by.at.as_millis();
    exec(
        conn,
        // The publishing task (#939) is the task of the run that creates
        // the file, or recreates it after a deletion; edits, deletions and
        // writes by you keep the one it has.
        "INSERT INTO memory_files
             (path, version, content, deleted, written_by_run, written_at, published_by_task)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, CASE WHEN ?4 THEN NULL ELSE
             (SELECT l.task_id FROM runs r JOIN lanes l ON l.id = r.lane_id WHERE r.id = ?5) END)
         ON CONFLICT (path) DO UPDATE SET version = excluded.version, content = excluded.content,
             deleted = excluded.deleted, written_by_run = excluded.written_by_run,
             written_at = excluded.written_at,
             published_by_task = CASE WHEN memory_files.deleted AND NOT excluded.deleted
                 THEN COALESCE(excluded.published_by_task, memory_files.published_by_task)
                 ELSE memory_files.published_by_task END",
        params![path, version, content, deleted, run.clone(), at],
    )
    .await?;
    let id: i64 = query_one(
        conn,
        concat!(
            "INSERT INTO memory_versions
             (id, path, version, content, deleted, written_by_run, written_at, written_by_call)
         VALUES (",
            crate::db::next_id_sql!("memory_versions"),
            ", ?1, ?2, ?3, ?4, ?5, ?6, ?7) RETURNING id"
        ),
        params![path, version, content, deleted, run, at, call],
        |row| Cols(row).i64(0),
    )
    .await?;
    Ok(MemoryFile {
        id: id.into(),
        path: path.to_owned(),
        content: content.to_owned(),
        version,
        written_by_run: by.run,
        deleted,
        written_at: by.at,
    })
}

/// Rewrites the index that lists each of `paths`, from the files it lists
/// as they now are: a new version only when its bytes change, a deletion
/// when it lists nothing.
async fn reindex_in(conn: &Connection, by: Stamp<'_>, paths: &[&str]) -> StoreResult<()> {
    let mut indexes: Vec<String> = paths.iter().filter_map(|path| index_for(path)).collect();
    indexes.dedup();
    for index in indexes {
        let dir = index.strip_suffix(INDEX_FILE).unwrap_or(&index);
        let files: Vec<(String, String)> = list_in(conn, dir)
            .await?
            .into_iter()
            .filter(|file| file.path != index)
            .map(|file| (file.path, file.content))
            .collect();
        let current = live_in(conn, &index).await?;
        if files.is_empty() {
            if current.is_some() {
                write_version(conn, by, &index, "", true).await?;
            }
            continue;
        }
        let text = render_index(&index, &files);
        if current.is_none_or(|file| file.content != text) {
            write_version(conn, by, &index, &text, false).await?;
        }
    }
    Ok(())
}

async fn write_owner_in(
    conn: &Connection,
    path: &str,
    content: &str,
    at: Timestamp,
) -> StoreResult<MemoryFile> {
    checked(path, content)?;
    let by = Stamp::owner(at);
    let file = write_version(conn, by, path, content, false).await?;
    reindex_in(conn, by, &[path]).await?;
    Ok(file)
}

/// A memory file a task's own runs changed, for its Reviewer (#808): its
/// content before the task first wrote it and after the task last did.
/// `None` is a file that did not exist then, or was deleted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskMemoryChange {
    /// The stored path, as `projects/<id>/…` or `space/…`.
    pub path: String,
    /// At most [`TASK_MEMORY_CHANGE_CHARS`] characters of each side.
    pub before: Option<String>,
    pub after: Option<String>,
    /// Whether either side was longer and so was cut short.
    pub cut: bool,
}

/// Characters of each side of a [`TaskMemoryChange`] read from the
/// database: a note has no write budget, so a giant one is never loaded
/// whole just to show a few thousand characters of its diff (#811).
pub const TASK_MEMORY_CHANGE_CHARS: i64 = 50_000;

impl HubDb {
    /// The memory files `task`'s runs changed (left as they found them is
    /// no change), in path order, leaving out what its Reviewers wrote in
    /// their review rounds: a review round sees only the implementation's
    /// changes, whichever agent made them.
    pub async fn task_memory_changes(&self, task: TaskId) -> StoreResult<Vec<TaskMemoryChange>> {
        let conn = self.db.reader()?;
        // Only each path's first and last task-written versions matter, so
        // only the version before the first and the last are read: a note
        // rewritten many times does not load every version (#811).
        query_all(
            &conn,
            "WITH written AS (
                 SELECT v.path, MIN(v.version) AS first, MAX(v.version) AS last
                 FROM memory_versions v
                 JOIN runs r ON r.id = v.written_by_run
                 JOIN lanes l ON l.id = r.lane_id
                 WHERE l.task_id = ?1
                   -- Not a run of a review round: its Reviewer's runs after the
                   -- submission, until another agent's run ends the round. The
                   -- same agent's runs as the task's implementer still count.
                   AND NOT EXISTS (
                       SELECT 1 FROM task_reviews w
                       WHERE w.task_id = ?1 AND w.reviewer = r.agent_id
                         AND r.id > w.submission_run
                         AND NOT EXISTS (
                             SELECT 1 FROM runs o
                             WHERE o.lane_id = r.lane_id AND o.id > w.submission_run
                               AND o.id < r.id AND o.agent_id IS NOT w.reviewer))
                 GROUP BY v.path
             )
             SELECT w.path,
                    (SELECT CASE WHEN b.deleted THEN NULL ELSE substr(b.content, 1, ?2) END
                     FROM memory_versions b WHERE b.path = w.path AND b.version = w.first - 1),
                    (SELECT CASE WHEN a.deleted THEN NULL ELSE substr(a.content, 1, ?2) END
                     FROM memory_versions a WHERE a.path = w.path AND a.version = w.last),
                    EXISTS (SELECT 1 FROM memory_versions x
                            WHERE x.path = w.path AND x.version IN (w.first - 1, w.last)
                              AND NOT x.deleted AND length(x.content) > ?2)
             FROM written w
             -- Compared whole here, so an edit past the cut is still a change.
             WHERE (SELECT CASE WHEN b.deleted THEN NULL ELSE b.content END
                    FROM memory_versions b WHERE b.path = w.path AND b.version = w.first - 1)
                IS NOT (SELECT CASE WHEN a.deleted THEN NULL ELSE a.content END
                        FROM memory_versions a WHERE a.path = w.path AND a.version = w.last)
             ORDER BY w.path",
            params![task.get(), TASK_MEMORY_CHANGE_CHARS],
            |row| {
                let c = Cols(row);
                Ok(TaskMemoryChange {
                    path: c.text(0)?,
                    before: c.opt_text(1)?,
                    after: c.opt_text(2)?,
                    cut: c.bool(3)?,
                })
            },
        )
        .await
    }

    /// Appends an older version's content as a new version under today's owner write rules.
    pub async fn rollback_memory(
        &self,
        path: &str,
        version: i64,
        at: Timestamp,
    ) -> StoreResult<MemoryFile> {
        validate_path(path)?;
        let tx = self.db.begin().await?;
        let conn = tx.conn();
        let previous = query_opt(
            conn,
            &format!("SELECT {VERSION_FIELDS} FROM memory_versions v WHERE v.path = ?1 AND v.version = ?2"),
            params![path, version],
            decode_file,
        )
        .await?
        .ok_or_else(|| StoreError::not_found("memory version", version))?;
        if previous.deleted {
            return Err(StoreError::Invalid(format!(
                "version {version} is a deletion"
            )));
        }
        let file = write_owner_in(conn, path, &previous.content, at).await?;
        tx.commit().await?;
        Ok(file)
    }

    /// Lists live memory files for `project`, excluding progress files of
    /// terminal (`done`, `failed`, `cancelled`) tasks so finished task notes
    /// do not bloat UI listings or wire payloads.
    pub async fn list_active_project_memory(
        &self,
        project: ProjectId,
    ) -> StoreResult<Vec<MemoryFile>> {
        let conn = self.db.reader()?;
        let root = format!("projects/{}/", project.get());
        let tasks_prefix = format!("{root}tasks/");
        let mut files = query_all(
            &conn,
            &format!(
                "SELECT {VERSION_FIELDS} FROM memory_files f
                 JOIN memory_versions v ON v.path = f.path AND v.version = f.version
                 WHERE f.deleted = 0
                   AND substr(f.path, 1, length(?1)) = ?1
                   AND substr(f.path, 1, length(?2)) != ?2
                 ORDER BY f.path"
            ),
            params![root.as_str(), tasks_prefix.as_str()],
            decode_file,
        )
        .await?;
        let active_tasks: Vec<TaskId> = query_all(
            &conn,
            "SELECT id FROM tasks
             WHERE project_id = ?1 AND status NOT IN ('done', 'failed', 'cancelled')
             ORDER BY id",
            params![project.get()],
            |row| Cols(row).id(0),
        )
        .await?;
        for task_id in active_tasks {
            let path = progress_path(project, task_id);
            if let Some(file) = live_in(&conn, &path).await? {
                files.push(file);
            }
        }
        files.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(files)
    }
}

#[async_trait]
impl MemoryStore for HubDb {
    async fn read(&self, path: &str) -> StoreResult<Option<MemoryFile>> {
        validate_path(path)?;
        let conn = self.db.reader()?;
        live_in(&conn, path).await
    }

    async fn write(&self, by: &MemoryAuthor, path: &str, content: &str) -> StoreResult<MemoryFile> {
        checked(path, content)?;
        let tx = self.db.begin().await?;
        let conn = tx.conn();
        check_lease(conn, &by.lease).await?;
        if let Some(file) = replayed_in(conn, by, path).await? {
            return Ok(file);
        }
        check_version(conn, by, path).await?;
        if by.expected_version.is_some()
            && let Some(current) = live_in(conn, path).await?
            && current.content == content
        {
            tx.commit().await?;
            return Ok(current);
        }
        let file = write_version(conn, by.into(), path, content, false).await?;
        reindex_in(conn, by.into(), &[path]).await?;
        tx.commit().await?;
        Ok(file)
    }

    async fn edit(
        &self,
        by: &MemoryAuthor,
        path: &str,
        old: &str,
        new: &str,
    ) -> StoreResult<MemoryFile> {
        validate_path(path)?;
        let tx = self.db.begin().await?;
        let conn = tx.conn();
        check_lease(conn, &by.lease).await?;
        if let Some(file) = replayed_in(conn, by, path).await? {
            return Ok(file);
        }
        check_version(conn, by, path).await?;
        let current = existing_in(conn, path).await?;
        let found = if old.is_empty() {
            0
        } else {
            current.content.matches(old).count()
        };
        if found != 1 {
            return Err(StoreError::Invalid(if found == 0 {
                format!("the text to replace does not occur in {path}; view it and try again")
            } else {
                format!(
                    "the text to replace occurs {found} times in {path}; include more of what \
                     is around it so that it occurs once"
                )
            }));
        }
        if by.expected_version.is_some() && old == new {
            tx.commit().await?;
            return Ok(current);
        }
        let content = current.content.replacen(old, new, 1);
        checked(path, &content)?;
        let file = write_version(conn, by.into(), path, &content, false).await?;
        reindex_in(conn, by.into(), &[path]).await?;
        tx.commit().await?;
        Ok(file)
    }

    async fn delete(&self, by: &MemoryAuthor, path: &str) -> StoreResult<MemoryFile> {
        unindexed(path)?;
        let tx = self.db.begin().await?;
        let conn = tx.conn();
        check_lease(conn, &by.lease).await?;
        if let Some(file) = replayed_in(conn, by, path).await? {
            return Ok(file);
        }
        check_version(conn, by, path).await?;
        existing_in(conn, path).await?;
        let file = write_version(conn, by.into(), path, "", true).await?;
        reindex_in(conn, by.into(), &[path]).await?;
        tx.commit().await?;
        Ok(file)
    }

    async fn rename(&self, by: &MemoryAuthor, from: &str, to: &str) -> StoreResult<MemoryFile> {
        unindexed(from)?;
        validate_path(to)?;
        if from == to {
            return Err(StoreError::Invalid(format!("{from} is already there")));
        }
        let tx = self.db.begin().await?;
        let conn = tx.conn();
        check_lease(conn, &by.lease).await?;
        if let Some(file) = replayed_in(conn, by, to).await? {
            return Ok(file);
        }
        check_version(conn, by, from).await?;
        let current = existing_in(conn, from).await?;
        // The content must be allowed where it lands.
        checked(to, &current.content)?;
        if live_in(conn, to).await?.is_some() {
            return Err(StoreError::Invalid(format!(
                "{to} already exists; delete it first or pick another name"
            )));
        }
        write_version(conn, by.into(), from, "", true).await?;
        let file = write_version(conn, by.into(), to, &current.content, false).await?;
        // A rename moves the file, not its publisher (#939).
        exec(
            conn,
            "UPDATE memory_files SET published_by_task =
                 (SELECT published_by_task FROM memory_files WHERE path = ?1)
             WHERE path = ?2",
            params![from, to],
        )
        .await?;
        reindex_in(conn, by.into(), &[from, to]).await?;
        tx.commit().await?;
        Ok(file)
    }

    async fn write_by_owner(
        &self,
        path: &str,
        content: &str,
        at: Timestamp,
    ) -> StoreResult<MemoryFile> {
        let tx = self.db.begin().await?;
        let file = write_owner_in(tx.conn(), path, content, at).await?;
        tx.commit().await?;
        Ok(file)
    }

    async fn delete_by_owner(&self, path: &str, at: Timestamp) -> StoreResult<MemoryFile> {
        unindexed(path)?;
        let tx = self.db.begin().await?;
        let conn = tx.conn();
        let by = Stamp::owner(at);
        existing_in(conn, path).await?;
        let file = write_version(conn, by, path, "", true).await?;
        reindex_in(conn, by, &[path]).await?;
        tx.commit().await?;
        Ok(file)
    }

    async fn list(&self, prefix: &str) -> StoreResult<Vec<MemoryFile>> {
        let conn = self.db.reader()?;
        list_in(&conn, prefix).await
    }

    async fn history(&self, path: &str) -> StoreResult<Vec<MemoryFile>> {
        validate_path(path)?;
        let conn = self.db.reader()?;
        query_all(
            &conn,
            &format!(
                "SELECT {VERSION_FIELDS} FROM memory_versions v WHERE v.path = ?1 ORDER BY v.version"
            ),
            params![path],
            decode_file,
        )
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::validate_path;

    #[test]
    fn paths_cannot_escape_the_memory_root() {
        for bad in ["", "/abs", "a/../b", "a//b", "a/", "./a", "a\\b", ".."] {
            assert!(validate_path(bad).is_err(), "{bad:?} should be rejected");
        }
        for good in ["space/instructions.md", "projects/3/notes/INDEX.md"] {
            assert!(validate_path(good).is_ok(), "{good:?} should be accepted");
        }
    }
}
