use std::sync::Arc;

use threadlane_core::store::MemoryStore;
use threadlane_core::time::SystemClock;

use super::*;
use crate::Bootstrap;

const DAY: i64 = 24 * 60 * 60 * 1000;
const NOW: Timestamp = Timestamp::from_millis(100 * DAY);

async fn hub() -> HubDb {
    HubDb::open_in_memory(&Bootstrap::default(), Arc::new(SystemClock))
        .await
        .unwrap()
}

async fn batch(db: &HubDb, sql: &str) {
    let tx = db.db.begin().await.unwrap();
    tx.conn().execute_batch(sql).await.unwrap();
    tx.commit().await.unwrap();
}

/// Writes `count` versions of `path` by you, a day apart, ending `last_day`
/// days before [`NOW`].
async fn versions(db: &HubDb, path: &str, count: i64, last_day: i64) {
    for n in 0..count {
        let at = NOW.as_millis() - (last_day + count - 1 - n) * DAY;
        db.write_by_owner(
            path,
            &format!("# Note\nVersion {}", n + 1),
            Timestamp::from_millis(at),
        )
        .await
        .unwrap();
    }
}

async fn kept(db: &HubDb, path: &str) -> Vec<i64> {
    db.history(path)
        .await
        .unwrap()
        .into_iter()
        .map(|file| file.version)
        .collect()
}

async fn prune_all(db: &HubDb) -> VersionPruningReport {
    let mut total = VersionPruningReport::default();
    loop {
        let report = db.prune_versions_batch(NOW, 7).await.unwrap();
        if report.is_empty() {
            return total;
        }
        total.removed_versions += report.removed_versions;
        total.trimmed_routine_runs += report.trimmed_routine_runs;
        total.removed_journal_rows += report.removed_journal_rows;
        total.removed_tool_calls += report.removed_tool_calls;
    }
}

#[tokio::test]
async fn the_setting_defaults_to_twenty_and_refuses_too_many() {
    let db = hub().await;
    assert_eq!(db.keep_versions().await.unwrap(), DEFAULT_KEEP_VERSIONS);
    db.set_keep_versions(5).await.unwrap();
    assert_eq!(db.keep_versions().await.unwrap(), 5);
    assert!(db.set_keep_versions(MAX_KEEP_VERSIONS + 1).await.is_err());
    assert_eq!(db.keep_versions().await.unwrap(), 5);
}

#[tokio::test]
async fn only_the_newest_versions_and_the_last_day_are_kept() {
    let db = hub().await;
    db.set_keep_versions(3).await.unwrap();
    // Eight old versions, then four written in the last day.
    versions(&db, "space/skills/rust-pr-review.md", 8, 2).await;
    for n in 0..4 {
        let at = Timestamp::from_millis(NOW.as_millis() - DAY / 2 + n);
        db.write_by_owner(
            "space/skills/rust-pr-review.md",
            &format!("# Skill\nNew {n}"),
            at,
        )
        .await
        .unwrap();
    }
    let report = prune_all(&db).await;
    // The newest three are v10..v12, and v9 is from the last day too.
    assert_eq!(
        kept(&db, "space/skills/rust-pr-review.md").await,
        vec![9, 10, 11, 12]
    );
    assert_eq!(report.removed_versions, 8);
    let live = db
        .read("space/skills/rust-pr-review.md")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        (live.version, live.content.as_str()),
        (12, "# Skill\nNew 3")
    );
}

#[tokio::test]
async fn recent_versions_are_kept_beyond_the_count() {
    let db = hub().await;
    db.set_keep_versions(2).await.unwrap();
    versions(&db, "projects/1/notes/a.md", 3, 2).await;
    for n in 0..5 {
        let at = Timestamp::from_millis(NOW.as_millis() - DAY / 2 + n);
        db.write_by_owner("projects/1/notes/a.md", &format!("# Note\nFresh {n}"), at)
            .await
            .unwrap();
    }
    prune_all(&db).await;
    assert_eq!(
        kept(&db, "projects/1/notes/a.md").await,
        vec![4, 5, 6, 7, 8]
    );
}

#[tokio::test]
async fn zero_keeps_everything() {
    let db = hub().await;
    db.set_keep_versions(0).await.unwrap();
    versions(&db, "projects/1/notes/a.md", 30, 2).await;
    assert!(prune_all(&db).await.is_empty());
    assert_eq!(kept(&db, "projects/1/notes/a.md").await.len(), 30);
}

#[tokio::test]
async fn a_deleted_file_keeps_the_content_it_can_be_restored_to() {
    let db = hub().await;
    db.set_keep_versions(1).await.unwrap();
    versions(&db, "projects/1/notes/gone.md", 4, 3).await;
    db.delete_by_owner(
        "projects/1/notes/gone.md",
        Timestamp::from_millis(NOW.as_millis() - 2 * DAY),
    )
    .await
    .unwrap();
    prune_all(&db).await;
    assert_eq!(kept(&db, "projects/1/notes/gone.md").await, vec![4, 5]);
    db.rollback_memory("projects/1/notes/gone.md", 4, NOW)
        .await
        .unwrap();
}

#[tokio::test]
async fn an_unfinished_tasks_writes_and_the_version_before_them_are_kept() {
    let db = hub().await;
    db.set_keep_versions(1).await.unwrap();
    batch(
        &db,
        r"
        INSERT INTO agents (id, name, role) VALUES (9, 'Eng', 'developer');
        INSERT INTO lanes (id, project_id, kind, task_id) VALUES (50, 1, 'task', 5);
        INSERT INTO tasks (id, project_id, lane_id, agent_id, title, goal, status, created_at, origin)
          VALUES (5, 1, 50, 9, 'Open', 'Do it', 'running', 0, 'user');
        INSERT INTO sessions (id, lane_id, status, created_at, last_active_at) VALUES (1, 50, 'closed', 0, 0);
        INSERT INTO runs (id, lane_id, session_id, machine_id, lease_epoch, status, started_at, ended_at)
          VALUES (7, 50, 1, 1, 1, 'committed', 0, 1);
        INSERT INTO memory_files (path, version, content, written_at) VALUES ('projects/1/notes/t.md', 6, 'v6', 1);
        INSERT INTO memory_versions (id, path, version, content, written_by_run, written_at) VALUES
          (1, 'projects/1/notes/t.md', 1, 'v1', NULL, 1),
          (2, 'projects/1/notes/t.md', 2, 'v2', NULL, 1),
          (3, 'projects/1/notes/t.md', 3, 'v3', 7, 1),
          (4, 'projects/1/notes/t.md', 4, 'v4', NULL, 1),
          (5, 'projects/1/notes/t.md', 5, 'v5', 7, 1),
          (6, 'projects/1/notes/t.md', 6, 'v6', NULL, 1);
        ",
    )
    .await;
    prune_all(&db).await;
    assert_eq!(
        kept(&db, "projects/1/notes/t.md").await,
        vec![2, 3, 4, 5, 6]
    );

    batch(&db, "UPDATE tasks SET status = 'done' WHERE id = 5;").await;
    prune_all(&db).await;
    assert_eq!(kept(&db, "projects/1/notes/t.md").await, vec![6]);
}

#[tokio::test]
async fn a_running_runs_writes_are_kept() {
    let db = hub().await;
    db.set_keep_versions(1).await.unwrap();
    batch(
        &db,
        r"
        INSERT INTO sessions (id, lane_id, status, created_at, last_active_at) VALUES (1, 1, 'open', 0, 0);
        INSERT INTO runs (id, lane_id, session_id, machine_id, lease_epoch, status, started_at)
          VALUES (7, 1, 1, 1, 1, 'active', 0);
        INSERT INTO memory_files (path, version, content, written_at) VALUES ('space/notes/a.md', 3, 'v3', 1);
        INSERT INTO memory_versions (id, path, version, content, written_by_run, written_at) VALUES
          (1, 'space/notes/a.md', 1, 'v1', NULL, 1),
          (2, 'space/notes/a.md', 2, 'v2', 7, 1),
          (3, 'space/notes/a.md', 3, 'v3', NULL, 1);
        ",
    )
    .await;
    prune_all(&db).await;
    assert_eq!(kept(&db, "space/notes/a.md").await, vec![2, 3]);
}

#[tokio::test]
async fn a_dreaming_project_keeps_what_it_has_not_reviewed_and_its_last_dream() {
    let db = hub().await;
    db.set_keep_versions(1).await.unwrap();
    batch(
        &db,
        r#"
        INSERT INTO timers (id, project_id, lane_id, category, due_at, instruction, status, created_by)
          VALUES (3, 1, 1, 'dreaming', 0, 'dream', 'active', 'system');
        INSERT INTO sessions (id, lane_id, status, created_at, last_active_at) VALUES (1, 1, 'closed', 0, 0);
        INSERT INTO events (id, project_id, lane_id, source, source_event_id, kind, payload, trust, requested, received_at, status)
          VALUES (40, 1, 1, 'timer', 'dream:1', 'dream', '{}', 'system', 1, 1, 'done');
        INSERT INTO runs (id, lane_id, session_id, machine_id, lease_epoch, status, started_at, ended_at)
          VALUES (8, 1, 1, 1, 1, 'committed', 1, 2);
        INSERT INTO run_events (run_id, event_id) VALUES (8, 40);
        INSERT INTO dream_batches (project_id, event_id, since_at, since_run, memory_id) VALUES (1, 40, 0, 0, 3);
        INSERT INTO memory_files (path, version, content, written_at) VALUES ('projects/1/notes/d.md', 6, 'v6', 1);
        INSERT INTO memory_versions (id, path, version, content, written_by_run, written_at) VALUES
          (1, 'projects/1/notes/d.md', 1, 'v1', NULL, 1),
          (2, 'projects/1/notes/d.md', 2, 'v2', 8, 1),
          (3, 'projects/1/notes/d.md', 3, 'v3', NULL, 1),
          (4, 'projects/1/notes/d.md', 4, 'v4', NULL, 1),
          (5, 'projects/1/notes/d.md', 5, 'v5', NULL, 1),
          (6, 'projects/1/notes/d.md', 6, 'v6', NULL, 1);
        "#,
    )
    .await;
    prune_all(&db).await;
    // v1 and v3 go; v2 is the last dream's write; v4..v6 are not reviewed.
    assert_eq!(kept(&db, "projects/1/notes/d.md").await, vec![2, 4, 5, 6]);

    // Without dreaming, the review no longer holds anything back.
    batch(&db, "UPDATE timers SET status = 'cancelled' WHERE id = 3;").await;
    prune_all(&db).await;
    assert_eq!(kept(&db, "projects/1/notes/d.md").await, vec![2, 6]);
}

#[tokio::test]
async fn old_routine_runs_lose_their_transcript_but_keep_history_usage_and_tasks() {
    let db = hub().await;
    db.set_keep_versions(2).await.unwrap();
    let old = NOW.as_millis() - 5 * DAY;
    let mut sql = String::from(
        "INSERT INTO sessions (id, lane_id, status, created_at, last_active_at) VALUES (1, 1, 'closed', 0, 0);\n",
    );
    // Routine 7 ran four times, routine 8 once, all five days ago.
    for (run, timer) in [(1, 7), (2, 7), (3, 8), (4, 7), (5, 7)] {
        sql.push_str(&format!(
            "INSERT INTO runs (id, lane_id, session_id, machine_id, lease_epoch, status, started_at, ended_at)
               VALUES ({run}, 1, 1, 1, {run}, 'committed', {old}, {old});
             INSERT INTO events (id, project_id, lane_id, source, source_event_id, kind, payload, trust, requested, received_at, status)
               VALUES ({run}, 1, 1, 'timer', '{timer}:{run}', 'timer_fired', '{{\"timer_id\":{timer},\"instruction\":\"Check\"}}', 'system', 1, {old}, 'done');
             INSERT INTO run_events (run_id, event_id) VALUES ({run}, {run});
             INSERT INTO journal (run_id, seq, at, entry) VALUES
               ({run}, 1, {old}, '{{\"type\":\"text\"}}'),
               ({run}, 2, {old}, '{{\"type\":\"tool_use\"}}'),
               ({run}, 3, {old}, '{{\"type\":\"finished\",\"usage\":{{}}}}');
             INSERT INTO tool_calls (run_id, call_key, tool, arguments, safe_to_repeat, status, result, started_at) VALUES
               ({run}, 'a', 'read_memory', '{{}}', 1, 'finished', '{{}}', {old}),
               ({run}, 'b', 'create_task', '{{}}', 0, 'finished', '{{\"task_id\":\"T-0001\"}}', {old});\n"
        ));
    }
    batch(&db, &sql).await;
    let before = db.routine_history(None, None).await.unwrap().len();

    let report = prune_all(&db).await;
    assert_eq!(
        report.trimmed_routine_runs, 2,
        "routine 7's two oldest runs"
    );
    assert_eq!(report.removed_journal_rows, 4);
    assert_eq!(report.removed_tool_calls, 2);

    let conn = db.db.reader().unwrap();
    let left: Vec<(i64, i64, i64)> = query_all(
        &conn,
        "SELECT r.id,
                (SELECT COUNT(*) FROM journal j WHERE j.run_id = r.id),
                (SELECT COUNT(*) FROM tool_calls c WHERE c.run_id = r.id)
         FROM runs r ORDER BY r.id",
        (),
        |row| {
            let c = Cols(row);
            Ok((c.i64(0)?, c.i64(1)?, c.i64(2)?))
        },
    )
    .await
    .unwrap();
    assert_eq!(
        left,
        vec![(1, 1, 1), (2, 1, 1), (3, 3, 2), (4, 3, 2), (5, 3, 2)]
    );
    let after = db.routine_history(None, None).await.unwrap();
    assert_eq!(after.len(), before, "every occurrence is still listed");
    assert!(after.iter().all(|occurrence| occurrence.tasks.len() == 1));
}

#[tokio::test]
async fn a_recent_routine_run_keeps_its_transcript() {
    let db = hub().await;
    db.set_keep_versions(1).await.unwrap();
    let recent = NOW.as_millis() - DAY / 2;
    let mut sql = String::from(
        "INSERT INTO sessions (id, lane_id, status, created_at, last_active_at) VALUES (1, 1, 'closed', 0, 0);\n",
    );
    for run in 1..=3 {
        sql.push_str(&format!(
            "INSERT INTO runs (id, lane_id, session_id, machine_id, lease_epoch, status, started_at, ended_at)
               VALUES ({run}, 1, 1, 1, {run}, 'committed', {recent}, {recent});
             INSERT INTO events (id, project_id, lane_id, source, source_event_id, kind, payload, trust, requested, received_at, status)
               VALUES ({run}, 1, 1, 'timer', '7:{run}', 'timer_fired', '{{\"timer_id\":7}}', 'system', 1, {recent}, 'done');
             INSERT INTO run_events (run_id, event_id) VALUES ({run}, {run});
             INSERT INTO journal (run_id, seq, at, entry) VALUES ({run}, 1, {recent}, '{{\"type\":\"text\"}}');\n"
        ));
    }
    batch(&db, &sql).await;
    assert!(prune_all(&db).await.is_empty());
}
