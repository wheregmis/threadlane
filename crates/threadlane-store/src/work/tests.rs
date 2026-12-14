use super::*;
use crate::Bootstrap;
use crate::db::exec;
use std::sync::Arc;
use threadlane_core::ids::LaneId;
use threadlane_core::model::{DecisionAnswer, TaskStatus};
use threadlane_core::store::{DecisionStore, TaskStore};
use threadlane_core::time::SystemClock;

async fn hub() -> HubDb {
    HubDb::open_in_memory(&Bootstrap::default(), Arc::new(SystemClock))
        .await
        .unwrap()
}

#[tokio::test]
async fn searches_scoped_outputs_and_reads_only_the_selected_attachment() {
    let db = hub().await;
    let tx = db.db.begin().await.unwrap();
    tx.conn().execute_batch(r#"
       INSERT INTO projects (id,name,max_parallel_tasks,created_at) VALUES (2,'Other',1,0);
       INSERT INTO memory_files(path,version,content,written_at) VALUES
         ('projects/1/notes/reports/weekly.md',1,'Test results',20),
         ('projects/2/notes/reports/private.md',1,'Other report',20);
       INSERT INTO events(project_id,lane_id,source,source_event_id,kind,payload,trust,requested,received_at)
         VALUES(1,1,'client','capture','user_message','{"images":[{"name":"capture.png","data":"AQID"}]}','user',1,10);
       INSERT INTO decisions(project_id,lane_id,tool,arguments,arguments_hash,kind,question,options,status,created_at,outcome)
         VALUES(1,1,'open_pull_request','{}','','input','?','[]','answered',30,'{"performed":true,"pull_request":"https://github.com/example/app/pull/9"}');
    "#).await.unwrap();
    tx.commit().await.unwrap();
    let rows = db.project_outputs(ProjectId(1), "").await.unwrap();
    assert_eq!(rows.len(), 3);
    assert!(matches!(&rows[0].source,OutputSource::PullRequest(url) if url.ends_with("/9")));
    assert!(
        matches!(&rows[1].source,OutputSource::Report(path) if path=="project/notes/reports/weekly.md")
    );
    assert_eq!(
        db.project_outputs(ProjectId(1), "WEEKLY").await.unwrap(),
        rows[1..2]
    );
    let OutputSource::Attachment { event, index } = rows[2].source else {
        panic!("image")
    };
    assert_eq!(
        db.output_image(ProjectId(1), event, index)
            .await
            .unwrap()
            .unwrap()
            .bytes(),
        [1, 2, 3]
    );
    assert!(
        db.output_image(ProjectId(2), event, index)
            .await
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn a_later_success_preserves_the_failed_occurrences_result() {
    let db = hub().await;
    let tx = db.db.begin().await.unwrap();
    tx.conn().execute_batch(r#"
        INSERT INTO sessions(id,lane_id,status,created_at,last_active_at) VALUES(1,1,'open',0,0);
        INSERT INTO runs(id,lane_id,session_id,machine_id,lease_epoch,status,started_at,ended_at,error,rationale)
          VALUES(1,1,1,1,1,'failed',11,12,'Runner unavailable',NULL),(2,1,1,1,2,'committed',21,22,NULL,'Checked');
        INSERT INTO events(id,project_id,lane_id,source,source_event_id,kind,payload,trust,requested,received_at,status)
          VALUES(1,1,1,'timer','7:10','timer_fired','{"timer_id":7,"instruction":"Check","occurrence":10}','system',1,10,'dead'),
                (2,1,1,'timer','7:20','timer_fired','{"timer_id":7,"instruction":"Check","occurrence":20}','system',1,20,'done');
        INSERT INTO run_events(run_id,event_id) VALUES(1,1),(2,2);
    "#).await.unwrap();
    tx.commit().await.unwrap();
    let all = db.routine_history(Some(TimerId(7)), None).await.unwrap();
    assert_eq!(all.len(), 2);
    assert_eq!(all[0].result.as_deref(), Some("Checked"));
    let older = db
        .routine_history(Some(TimerId(7)), Some(all[0].event))
        .await
        .unwrap();
    assert_eq!(older, all[1..]);
    assert_eq!(older[0].result.as_deref(), Some("Runner unavailable"));
    assert_eq!(older[0].started, Some(Timestamp::from_millis(11)));
}

#[tokio::test]
async fn usage_includes_failed_runs_and_counts_only_the_latest_report_once() {
    let db = hub().await;
    let tx = db.db.begin().await.unwrap();
    tx.conn().execute_batch(r#"
       INSERT INTO sessions (id,lane_id,status,created_at,last_active_at) VALUES(1,1,'open',0,0);
       INSERT INTO runs(id,lane_id,session_id,machine_id,lease_epoch,backend,status,started_at,ended_at)
         VALUES(1,1,1,1,1,'claude','committed',10,20),(2,1,1,1,1,'claude','failed',20,30);
       INSERT INTO journal(run_id,seq,at,entry) VALUES
         (1,1,15,'{"type":"finished","usage":{"usage":{"input_tokens":100}}}'),
         (1,2,20,'{"type":"finished","usage":{"usage":{"input_tokens":12,"output_tokens":3},"total_cost_usd":0.25}}');
    "#).await.unwrap();
    tx.commit().await.unwrap();
    let g = db
        .space_usage(Timestamp::EPOCH, Timestamp::from_millis(30))
        .await
        .unwrap()
        .pop()
        .unwrap();
    assert_eq!(
        (
            g.runs,
            g.duration_ms,
            g.tokens,
            g.token_reports,
            g.cost_reports
        ),
        (2, 20, 15, 1, 1)
    );
    assert_eq!(g.cost, 0.25);
    assert!(g.tasks.is_empty());
}

/// Runs `(id, session, backend, started_at, usage)` on lane 1, one session per backend, where
/// `usage` is the finished entry's `usage` JSON or `None` for a run that reported nothing.
async fn usage_db(runs: &[(i64, i64, &str, i64, Option<&str>)]) -> HubDb {
    let db = hub().await;
    let tx = db.db.begin().await.unwrap();
    for (id, session, backend, started, usage) in runs {
        exec(
            tx.conn(),
            "INSERT OR IGNORE INTO sessions(id,lane_id,status,created_at,last_active_at)
             VALUES(?1,1,'closed',0,0)",
            params![*session],
        )
        .await
        .unwrap();
        exec(
            tx.conn(),
            "INSERT INTO runs(id,lane_id,session_id,machine_id,lease_epoch,backend,status,started_at,ended_at)
             VALUES(?1,1,?2,1,1,?3,'committed',?4,?4+1)",
            params![*id, *session, *backend, *started],
        )
        .await
        .unwrap();
        if let Some(usage) = usage {
            exec(
                tx.conn(),
                "INSERT INTO journal(run_id,seq,at,entry)
                 VALUES(?1,1,?2,json_object('type','finished','usage',json(?3)))",
                params![*id, *started, *usage],
            )
            .await
            .unwrap();
        }
    }
    tx.commit().await.unwrap();
    db
}

async fn usage_since(db: &HubDb, since: i64) -> UsageGroup {
    let mut groups = db
        .space_usage(Timestamp::from_millis(since), Timestamp::from_millis(100))
        .await
        .unwrap();
    assert_eq!(groups.len(), 1);
    groups.pop().unwrap()
}

fn claude(cost: f64, input: u64) -> String {
    json!({"total_cost_usd": cost, "usage": {"input_tokens": input, "output_tokens": 1,
        "cache_read_input_tokens": 100, "cache_creation_input_tokens": 10}})
    .to_string()
}

fn codex(input: u64, output: u64) -> String {
    json!({"usage": {"input_tokens": input, "cached_input_tokens": input / 2, "output_tokens": output}})
        .to_string()
}

#[tokio::test]
async fn usage_counts_a_resumed_claude_sessions_cost_once() {
    let (a, b, c) = (claude(0.5, 1), claude(0.75, 2), claude(1.0, 3));
    let db = usage_db(&[
        (1, 1, "claude", 10, Some(&a)),
        (2, 1, "claude", 20, Some(&b)),
        (3, 1, "claude", 30, Some(&c)),
    ])
    .await;
    let g = usage_since(&db, 0).await;
    assert_eq!(g.cost, 1.0);
    // Claude's tokens are per run, with cache reads and writes: 3 * 111 + (1 + 2 + 3).
    assert_eq!((g.tokens, g.token_reports, g.cost_reports), (339, 3, 3));
    assert_eq!(
        g.cache,
        Some(CacheUsage {
            read_tokens: 300,
            input_tokens: 336,
            reports: 3
        }),
    );
    let per_run = db.lane_run_usage(LaneId(1)).await.unwrap();
    assert_eq!(per_run[&RunId(2)].input_tokens, Some(112));
    assert_eq!(per_run[&RunId(2)].output_tokens, Some(1));
    assert_eq!(per_run[&RunId(2)].cost_usd, Some(0.25));
}

#[tokio::test]
async fn usage_counts_a_resumed_codex_sessions_tokens_once() {
    let (a, b, c) = (codex(100, 10), codex(250, 25), codex(400, 40));
    let db = usage_db(&[
        (1, 1, "codex", 10, Some(&a)),
        (2, 1, "codex", 20, Some(&b)),
        (3, 1, "codex", 30, Some(&c)),
    ])
    .await;
    let g = usage_since(&db, 0).await;
    assert_eq!((g.tokens, g.token_reports, g.cost_reports), (440, 3, 0));
    assert_eq!(
        g.cache,
        Some(CacheUsage {
            read_tokens: 200,
            input_tokens: 400,
            reports: 3
        })
    );
    let per_run = db.lane_run_usage(LaneId(1)).await.unwrap();
    assert_eq!(
        (
            per_run[&RunId(3)].input_tokens,
            per_run[&RunId(3)].output_tokens
        ),
        (Some(150), Some(15))
    );
}

#[tokio::test]
async fn usage_takes_a_total_that_restarted_lower_as_is() {
    let (a, b, c, d) = (codex(100, 0), codex(300, 0), codex(50, 0), codex(120, 0));
    let db = usage_db(&[
        (1, 1, "codex", 10, Some(&a)),
        (2, 1, "codex", 20, Some(&b)),
        (3, 1, "codex", 30, Some(&c)),
        (4, 1, "codex", 40, Some(&d)),
    ])
    .await;
    let g = usage_since(&db, 0).await;
    assert_eq!(g.tokens, 100 + 200 + 50 + 70);
    assert_eq!(
        g.cache,
        Some(CacheUsage {
            read_tokens: 210,
            input_tokens: 420,
            reports: 4
        })
    );
}

#[tokio::test]
async fn usage_cache_coverage_excludes_unknown_and_unpaired_codex_deltas() {
    let incomplete = json!({"usage": {"input_tokens": 200, "output_tokens": 20}}).to_string();
    let bad_delta = json!({"usage": {"input_tokens": 410, "cached_input_tokens": 390}}).to_string();
    let (a, c, d) = (codex(100, 10), codex(300, 30), codex(400, 40));
    let db = usage_db(&[
        (1, 1, "codex", 10, Some(&a)),
        (2, 1, "codex", 20, Some(&incomplete)),
        (3, 1, "codex", 30, Some(&c)),
        (4, 1, "codex", 40, Some(&d)),
        (5, 1, "codex", 50, Some(&bad_delta)),
    ])
    .await;
    assert_eq!(
        usage_since(&db, 0).await.cache,
        Some(CacheUsage {
            read_tokens: 100,
            input_tokens: 200,
            reports: 2
        })
    );
    assert_eq!(usage_since(&db, 50).await.cache, None);
}

#[tokio::test]
async fn usage_cache_distinguishes_zero_from_a_missing_report() {
    let zero = json!({"usage": {"input_tokens": 100, "cache_read_input_tokens": 0}}).to_string();
    let unknown = json!({"usage": {"input_tokens": 90}}).to_string();
    let db = usage_db(&[
        (1, 1, "claude", 10, Some(&zero)),
        (2, 1, "claude", 20, Some(&unknown)),
    ])
    .await;
    assert_eq!(
        usage_since(&db, 0).await.cache,
        Some(CacheUsage {
            read_tokens: 0,
            input_tokens: 100,
            reports: 1
        })
    );
    assert_eq!(usage_since(&db, 20).await.cache, None);
}

#[tokio::test]
async fn usage_differences_across_a_run_that_reported_nothing() {
    let (a, c) = (claude(0.5, 0), claude(0.8, 0));
    let db = usage_db(&[
        (1, 1, "claude", 10, Some(&a)),
        (2, 1, "claude", 20, None),
        (3, 1, "claude", 30, Some("{}")),
        (4, 1, "claude", 40, Some(&c)),
        // Another session's total is its own.
        (5, 2, "claude", 50, Some(&a)),
    ])
    .await;
    let g = usage_since(&db, 0).await;
    assert_eq!((g.runs, g.cost_reports), (5, 3));
    assert!((g.cost - 1.3).abs() < 1e-9, "{}", g.cost);
    let per_run = db.lane_run_usage(LaneId(1)).await.unwrap();
    assert!(!per_run.contains_key(&RunId(2)) && !per_run.contains_key(&RunId(3)));
    assert!((per_run[&RunId(4)].cost_usd.unwrap() - 0.3).abs() < 1e-9);
}

#[tokio::test]
async fn usage_window_starting_mid_session_subtracts_the_earlier_total() {
    let (a, b) = (claude(0.5, 0), claude(0.8, 0));
    let (c, d) = (codex(100, 10), codex(250, 25));
    let db = usage_db(&[
        (1, 1, "claude", 10, Some(&a)),
        (2, 1, "claude", 30, Some(&b)),
        (3, 2, "codex", 10, Some(&c)),
        (4, 2, "codex", 30, Some(&d)),
    ])
    .await;
    let groups = db
        .space_usage(Timestamp::from_millis(20), Timestamp::from_millis(100))
        .await
        .unwrap();
    let [claude, codex] = groups.as_slice() else {
        panic!("{groups:?}")
    };
    assert_eq!((claude.runs, claude.cost_reports), (1, 1));
    assert!((claude.cost - 0.3).abs() < 1e-9, "{}", claude.cost);
    assert_eq!((codex.runs, codex.tokens), (1, 165));
}

#[tokio::test]
async fn owner_can_request_changes_then_accept_the_revised_result() {
    let db = hub().await;
    let tx = db.db.begin().await.unwrap();
    tx.conn().execute_batch(r#"
       INSERT INTO agents(id,name,role) VALUES (99,'Reviewer','reviewer');
       INSERT INTO lanes(id,project_id,kind,task_id) VALUES(2,1,'task',1);
       INSERT INTO tasks(id,project_id,lane_id,agent_id,title,goal,origin,status,created_by_call,result,created_at)
        VALUES(1,1,2,99,'Review loading','Check the changes','user','running','workflow-review:1:test','{"summary":"First"}',0);
       INSERT INTO sessions(id,lane_id,status,created_at,last_active_at) VALUES(1,2,'open',0,0);
       INSERT INTO runs(id,lane_id,session_id,machine_id,lease_epoch,status,started_at,ended_at)
        VALUES(1,2,1,1,1,'committed',0,5),(2,2,1,1,2,'committed',6,10),(3,2,1,1,3,'committed',11,15);
    "#).await.unwrap();
    tx.commit().await.unwrap();
    for (run, answer, summary) in [(1, 1, "First"), (2, 0, "Revised")] {
        let tx = db.db.begin().await.unwrap();
        exec(
            tx.conn(),
            "UPDATE tasks SET status='running',result=?1 WHERE id=1",
            params![json!({"summary":summary}).to_string()],
        )
        .await
        .unwrap();
        crate::task::on_run_committed(tx.conn(), LaneId(2), RunId(run), db.now())
            .await
            .unwrap();
        tx.commit().await.unwrap();
        assert_eq!(
            db.task(TaskId(1)).await.unwrap().unwrap().status,
            TaskStatus::WaitingOnYou
        );
        let decisions = db.pending_decisions(LaneId(2)).await.unwrap();
        assert_eq!(decisions.len(), 1);
        db.answer(
            decisions[0].id,
            &DecisionAnswer {
                option: answer,
                note: None,
                standing_rule: false,
                answered_at: db.now(),
            },
        )
        .await
        .unwrap();
        if answer == 1 {
            assert!(db.task(TaskId(1)).await.unwrap().unwrap().result.is_none());
        }
    }
    let tx = db.db.begin().await.unwrap();
    exec(
        tx.conn(),
        "UPDATE tasks SET status='running' WHERE id=1",
        (),
    )
    .await
    .unwrap();
    crate::task::on_run_committed(tx.conn(), LaneId(2), RunId(3), db.now())
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(
        db.task(TaskId(1)).await.unwrap().unwrap().status,
        TaskStatus::Done
    );
}

#[tokio::test]
async fn a_sessions_context_is_its_latest_runs_last_request() {
    let last = |input: u64| {
        json!({"usage": {"input_tokens": 999, "iterations": [{"input_tokens": input,
            "cache_read_input_tokens": 100, "cache_creation_input_tokens": 10}]}})
        .to_string()
    };
    let (a, b, c) = (last(1), last(2), codex(400, 40));
    let db = usage_db(&[
        (1, 1, "claude", 10, Some(&a)),
        (2, 1, "claude", 20, Some(&b)),
        (3, 2, "codex", 30, Some(&c)),
    ])
    .await;
    assert_eq!(db.session_context_tokens(SessionId(1)).await.unwrap(), 112);
    assert_eq!(db.session_context_tokens(SessionId(2)).await.unwrap(), 0);
    assert_eq!(db.session_context_tokens(SessionId(9)).await.unwrap(), 0);
}

#[tokio::test]
async fn a_sessions_context_is_its_last_message_iteration() {
    // A run that grew past the lead limit and then compacted: the context is the last
    // `message` iteration, not the first or the compaction.
    let grown = json!({"usage": {"iterations": [
        {"type": "message", "input_tokens": 10, "cache_read_input_tokens": 90_000},
        {"type": "message", "input_tokens": 10, "cache_read_input_tokens": 160_000},
        {"type": "compaction", "input_tokens": 170_000},
    ]}})
    .to_string();
    let compacted = json!({"usage": {"iterations": [
        {"type": "message", "input_tokens": 5, "cache_read_input_tokens": 160_000},
        {"type": "compaction", "input_tokens": 160_000},
        {"type": "message", "input_tokens": 5, "cache_creation_input_tokens": 20_000},
    ]}})
    .to_string();
    let db = usage_db(&[
        (1, 1, "claude", 10, Some(&grown)),
        (2, 2, "claude", 20, Some(&compacted)),
    ])
    .await;
    assert_eq!(
        db.session_context_tokens(SessionId(1)).await.unwrap(),
        160_010
    );
    assert_eq!(
        db.session_context_tokens(SessionId(2)).await.unwrap(),
        20_005
    );
}

#[tokio::test]
async fn project_runs_pages_mixed_rows_and_keeps_to_the_project_and_its_lead() {
    let db = hub().await;
    let tx = db.db.begin().await.unwrap();
    tx.conn().execute_batch(r#"
        INSERT INTO projects (id,name,max_parallel_tasks,created_at) VALUES (2,'Other',1,0);
        INSERT INTO lanes(id,project_id,kind,task_id) VALUES(20,1,'task',5),(30,2,'lead',NULL);
        INSERT INTO sessions(id,lane_id,status,created_at,last_active_at)
          VALUES(1,1,'open',0,0),(2,20,'open',0,0),(3,30,'open',0,0);
        INSERT INTO runs(id,lane_id,session_id,machine_id,lease_epoch,status,started_at,ended_at,error,rationale)
          VALUES(1,1,1,1,1,'failed',100,101,'Runner unavailable',NULL),
                (2,1,1,1,2,'committed',200,201,NULL,replace(hex(zeroblob(2500)),'0','x')),
                (3,1,1,1,3,'abandoned',150,151,'Lease lost',NULL),
                (4,20,2,1,1,'failed',160,161,'Task failed',NULL),
                (5,30,3,1,1,'failed',170,171,'Other project',NULL);
        INSERT INTO events(id,project_id,lane_id,source,source_event_id,kind,payload,trust,requested,received_at,status,status_reason)
          VALUES(1,1,1,'timer','7:90','timer_fired','{"timer_id":7,"instruction":"Check","occurrence":90}','system',1,90,'done',NULL),
                (2,1,1,'timer','7:150','timer_fired','{"timer_id":7,"instruction":"Check","occurrence":150}','system',1,150,'dead','Retries ran out');
        INSERT INTO run_events(run_id,event_id) VALUES(1,1),(2,1);
    "#).await.unwrap();
    tx.commit().await.unwrap();
    let all = db.project_runs(ProjectId(1), None, None, 50).await.unwrap();
    let keys: Vec<_> = all
        .iter()
        .map(|row| (row.position.at.as_millis(), row.position.key))
        .collect();
    // A retried event shows both runs; the abandoned lead run and the dead
    // occurrence share a time; the task lane's failure and Other's are left out.
    assert_eq!(keys, [(200, 2), (150, 3), (150, -2), (100, 1)]);
    assert_eq!(all[3].error.as_deref(), Some("Runner unavailable"));
    assert_eq!(all[3].timer, Some(TimerId(7)));
    assert_eq!(all[2].run, None);
    assert_eq!(
        (all[2].status.as_str(), all[2].error.as_deref()),
        ("dead", Some("Retries ran out"))
    );
    assert_eq!((all[1].status.as_str(), all[1].timer), ("abandoned", None));
    assert_eq!(
        all[0].note.as_ref().map(|note| note.chars().count()),
        Some(4000)
    );

    let first = db.project_runs(ProjectId(1), None, None, 2).await.unwrap();
    assert_eq!(first, all[..2]);
    let rest = db
        .project_runs(ProjectId(1), None, Some(first[1].position), 2)
        .await
        .unwrap();
    assert_eq!(rest, all[2..]);
    let rest = db
        .project_runs(ProjectId(1), None, Some(rest[0].position), 2)
        .await
        .unwrap();
    assert_eq!(rest, all[3..]);

    let timer = db
        .project_runs(ProjectId(1), Some(TimerId(7)), None, 50)
        .await
        .unwrap();
    assert_eq!(
        timer.len(),
        3,
        "a timer's runs leave the lead's own failures out"
    );
    assert!(
        db.project_runs(ProjectId(2), Some(TimerId(7)), None, 50)
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn a_run_shared_by_two_routines_is_one_row_naming_both_and_each_routine_finds_it() {
    let db = hub().await;
    let tx = db.db.begin().await.unwrap();
    tx.conn().execute_batch(r#"
        INSERT INTO projects (id,name,max_parallel_tasks,created_at) VALUES (2,'Other',1,0);
        INSERT INTO lanes(id,project_id,kind,task_id) VALUES(30,2,'lead',NULL);
        INSERT INTO sessions(id,lane_id,status,created_at,last_active_at)
          VALUES(1,1,'open',0,0),(3,30,'open',0,0);
        INSERT INTO runs(id,lane_id,session_id,machine_id,lease_epoch,status,started_at,ended_at,error,rationale)
          VALUES(1,1,1,1,1,'committed',100,101,NULL,'Fine'),
                (2,1,1,1,2,'failed',200,201,'codex exited with code 1',NULL),
                (3,1,1,1,3,'committed',300,301,NULL,'Fine');
        INSERT INTO events(id,project_id,lane_id,source,source_event_id,kind,payload,trust,requested,received_at,status,status_reason)
          VALUES(1,1,1,'timer','7:90','timer_fired','{"timer_id":7,"category":"schedule","instruction":"Check CI","occurrence":90}','system',1,90,'done',NULL),
                (2,1,1,'timer','8:190','timer_fired','{"timer_id":8,"category":"schedule","instruction":"Check mail","occurrence":190}','system',1,190,'dead','Retries ran out'),
                (3,1,1,'timer','7:195','timer_fired','{"timer_id":7,"category":"schedule","instruction":"Check CI","occurrence":195}','system',1,195,'dead','Retries ran out'),
                (4,1,1,'timer','8:290','timer_fired','{"timer_id":8,"category":"schedule","instruction":"Check mail","occurrence":290}','system',1,290,'done',NULL),
                (5,1,1,'timer','9:250','timer_fired','{"timer_id":9,"category":"schedule","instruction":"Weekly","occurrence":250}','system',1,250,'pending',NULL),
                (6,2,30,'timer','5:195','timer_fired','{"timer_id":5,"category":"schedule","instruction":"Elsewhere","occurrence":195}','system',1,195,'done',NULL),
                (7,1,1,'timer','10:198','timer_fired','{"timer_id":10,"category":"follow_up","instruction":"Look again","occurrence":198}','system',1,198,'done',NULL);
        INSERT INTO run_events(run_id,event_id) VALUES(1,1),(2,2),(2,3),(2,6),(2,7),(3,4);
    "#).await.unwrap();
    tx.commit().await.unwrap();

    let all = db.project_runs(ProjectId(1), None, None, 50).await.unwrap();
    let keys: Vec<_> = all
        .iter()
        .map(|row| (row.position.at.as_millis(), row.position.key))
        .collect();
    // The batched failure is one row; the unclaimed weekly event has no run.
    assert_eq!(keys, [(300, 3), (250, -5), (200, 2), (100, 1)]);
    let shared = &all[2];
    assert_eq!(shared.run, Some(RunId(2)));
    assert_eq!(shared.status, "failed");
    assert_eq!(shared.error.as_deref(), Some("codex exited with code 1"));
    assert_eq!(
        shared.shared_with,
        [TimerId(7), TimerId(8)],
        "both routines, and not the other project's or the follow-up"
    );
    assert_eq!(
        shared.timer,
        Some(TimerId(8)),
        "the earliest event's routine"
    );
    assert!(all[0].shared_with.is_empty(), "a run of one routine");
    assert!(all[1].shared_with.is_empty(), "an occurrence with no run");
    assert_eq!(all[1].timer, Some(TimerId(9)));

    for timer in [7, 8] {
        let only = db
            .project_runs(ProjectId(1), Some(TimerId(timer)), None, 50)
            .await
            .unwrap();
        let found: Vec<_> = only
            .iter()
            .filter(|row| row.run == Some(RunId(2)))
            .collect();
        assert_eq!(found.len(), 1, "routine {timer} finds the shared run once");
        assert_eq!(found[0].timer, Some(TimerId(timer)));
        assert_eq!(found[0].shared_with, [TimerId(7), TimerId(8)]);
        assert_eq!(found[0].error.as_deref(), Some("codex exited with code 1"));
    }

    // One row per page: the shared run is neither repeated nor dropped.
    let mut paged = Vec::new();
    let mut before = None;
    loop {
        let page = db
            .project_runs(ProjectId(1), None, before, 1)
            .await
            .unwrap();
        let Some(last) = page.last() else { break };
        before = Some(last.position);
        paged.extend(page);
    }
    assert_eq!(paged, all);
}

#[tokio::test]
async fn edit_timer_changes_only_what_it_is_given_and_refuses_ended_timers() {
    use threadlane_core::model::{
        NewTimer, Recurrence, Rule, TimerCategory, TimerCreator, TimerStatus,
    };
    use threadlane_core::store::TimerStore;
    let db = hub().await;
    let daily = |hour| Recurrence {
        rule: Rule::Daily { hour, minute: 0 },
        zone: "UTC".into(),
    };
    let new = |category, recurrence, call: &str| NewTimer {
        project_id: ProjectId(1),
        lane_id: LaneId(1),
        agent_id: None,
        task_ref: None,
        category,
        due_at: Timestamp::from_millis(1000),
        recurrence,
        instruction: "Check".into(),
        created_by: TimerCreator::Agent,
        created_by_call: Some(call.into()),
        requested: false,
    };
    let routine = db
        .create_timer(&new(TimerCategory::Schedule, Some(daily(9)), "a"))
        .await
        .unwrap();
    let follow_up = db
        .create_timer(&new(TimerCategory::FollowUp, None, "b"))
        .await
        .unwrap();
    let named = db
        .edit_timer(routine.id, Some("Check twice"), None)
        .await
        .unwrap();
    assert_eq!(
        (
            named.instruction.as_str(),
            named.recurrence.as_ref(),
            named.due_at
        ),
        ("Check twice", Some(&daily(9)), routine.due_at)
    );
    let moved = db
        .edit_timer(
            routine.id,
            None,
            Some((&daily(10), Timestamp::from_millis(5000))),
        )
        .await
        .unwrap();
    assert_eq!(
        (
            moved.instruction.as_str(),
            moved.recurrence.as_ref(),
            moved.due_at
        ),
        (
            "Check twice",
            Some(&daily(10)),
            Timestamp::from_millis(5000)
        )
    );
    assert!(matches!(
        db.edit_timer(
            follow_up.id,
            None,
            Some((&daily(9), Timestamp::from_millis(1)))
        )
        .await,
        Err(StoreError::Invalid(_))
    ));
    db.cancel_timer(routine.id).await.unwrap();
    assert!(matches!(
        db.edit_timer(routine.id, Some("Late"), None).await,
        Err(StoreError::Conflict(_))
    ));
    let ended = db.timer(routine.id).await.unwrap().unwrap();
    assert_eq!(
        (ended.status, ended.instruction.as_str()),
        (TimerStatus::Cancelled, "Check twice")
    );
}

#[tokio::test]
async fn a_run_that_took_a_follow_up_before_its_routine_is_shown_as_that_routine_s() {
    // The follow-up fired first, so it has the lower event id, but the row
    // is the routine's: a follow-up is no routine.
    let db = hub().await;
    let tx = db.db.begin().await.unwrap();
    tx.conn().execute_batch(r#"
        INSERT INTO sessions(id,lane_id,status,created_at,last_active_at) VALUES(1,1,'open',0,0);
        INSERT INTO runs(id,lane_id,session_id,machine_id,lease_epoch,status,started_at,ended_at,error,rationale)
          VALUES(1,1,1,1,1,'committed',100,101,NULL,'Fine');
        INSERT INTO events(id,project_id,lane_id,source,source_event_id,kind,payload,trust,requested,received_at,status,status_reason)
          VALUES(1,1,1,'timer','9:80','timer_fired','{"timer_id":9,"category":"follow_up","instruction":"Look again","occurrence":80}','system',1,80,'done',NULL),
                (2,1,1,'timer','7:90','timer_fired','{"timer_id":7,"category":"schedule","instruction":"Check CI","occurrence":90}','system',1,90,'done',NULL);
        INSERT INTO run_events(run_id,event_id) VALUES(1,1),(1,2);
    "#).await.unwrap();
    tx.commit().await.unwrap();

    let all = db.project_runs(ProjectId(1), None, None, 50).await.unwrap();
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].timer, Some(TimerId(7)));
    assert!(all[0].shared_with.is_empty(), "one routine");
}

#[tokio::test]
async fn routine_usage_counts_a_shared_run_once_in_its_own_bucket_and_unknowns_as_unknown() {
    // Run 2 also took a follow-up, and run 5 took only one: a follow-up is
    // no routine, so neither makes a bucket of its own.
    let db = hub().await;
    let tx = db.db.begin().await.unwrap();
    tx.conn().execute_batch(r#"
        INSERT INTO sessions(id,lane_id,status,created_at,last_active_at) VALUES(1,1,'open',0,0);
        INSERT INTO timers(id,project_id,lane_id,category,due_at,instruction,status,created_by,fire_count,requested)
          VALUES(7,1,1,'schedule',0,'Check CI','active','user',0,1),
                (8,1,1,'schedule',0,'Check mail','active','user',0,1),
                (9,1,1,'follow_up',0,'Look again','done','agent',0,1);
        INSERT INTO runs(id,lane_id,session_id,machine_id,lease_epoch,backend,status,started_at,ended_at)
          VALUES(1,1,1,1,1,'claude','committed',10,11),(2,1,1,1,2,'claude','committed',20,21),
                (3,1,1,1,3,'claude','failed',30,31),(4,1,1,1,4,'claude','committed',40,41),
                (5,1,1,1,5,'claude','committed',50,51),(6,1,1,1,6,'claude','committed',60,61);
        INSERT INTO journal(run_id,seq,at,entry) VALUES
          (1,1,11,'{"type":"finished","usage":{"usage":{"input_tokens":100,"output_tokens":10},"total_cost_usd":0.5}}'),
          (2,1,21,'{"type":"finished","usage":{"usage":{"input_tokens":300,"output_tokens":30}}}'),
          (4,1,41,'{"type":"finished","usage":{"usage":{"input_tokens":500,"output_tokens":50},"total_cost_usd":1.0}}'),
          (6,1,61,'{"type":"finished","usage":{"usage":{"input_tokens":700,"output_tokens":70}}}');
        INSERT INTO events(id,project_id,lane_id,source,source_event_id,kind,payload,trust,requested,received_at,status)
          VALUES(1,1,1,'timer','7:9','timer_fired','{"timer_id":7,"category":"schedule"}','system',1,9,'done'),
                (2,1,1,'timer','7:19','timer_fired','{"timer_id":7,"category":"schedule"}','system',1,19,'done'),
                (3,1,1,'timer','7:29','timer_fired','{"timer_id":7,"category":"schedule"}','system',1,29,'dead'),
                (4,1,1,'timer','7:39','timer_fired','{"timer_id":7,"category":"schedule"}','system',1,39,'done'),
                (5,1,1,'timer','8:39','timer_fired','{"timer_id":8,"category":"schedule"}','system',1,39,'done'),
                (6,1,1,'web','m-1','user_message','{}','owner',1,49,'done'),
                (7,1,1,'timer','8:59','timer_fired','{"timer_id":8,"category":"schedule"}','system',1,59,'done'),
                (8,1,1,'timer','9:18','timer_fired','{"timer_id":9,"category":"follow_up"}','system',1,18,'done'),
                (9,1,1,'timer','9:48','timer_fired','{"timer_id":9,"category":"follow_up"}','system',1,48,'done');
        INSERT INTO run_events(run_id,event_id) VALUES(1,1),(2,2),(2,8),(3,3),(4,4),(4,5),(5,6),(5,9),(6,7);
    "#).await.unwrap();
    tx.commit().await.unwrap();
    let usage = db
        .routine_usage(Timestamp::EPOCH, Timestamp::from_millis(100))
        .await
        .unwrap();
    let rows: Vec<_> = usage
        .iter()
        .map(|u| {
            (
                u.routines.iter().map(|t| t.get()).collect::<Vec<_>>(),
                u.runs,
                u.token_reports,
                u.tokens,
                u.median_tokens,
                u.cost_reports,
                u.run_ids.iter().map(|r| r.get()).collect::<Vec<_>>(),
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            (vec![8], 1, 1, 770, Some(770), 0, vec![6]),
            (vec![7, 8], 1, 1, 550, Some(550), 1, vec![4]),
            // Run 3 reported nothing: counted as a run, not as zero tokens.
            (vec![7], 3, 2, 440, Some(220), 1, vec![3, 2, 1]),
        ],
        "run 5, a message and a follow-up, is no routine's"
    );
    assert!(usage[1].shared() && usage[1].instruction.is_none());
    assert_eq!(usage[2].instruction.as_deref(), Some("Check CI"));
    assert_eq!(usage[2].cost, 0.5);
    let total: u64 = usage.iter().map(|u| u.runs).sum();
    assert_eq!(total, 5, "each routine run once");
}

#[tokio::test]
async fn task_outputs_are_scoped_to_the_project_and_task_and_deduplicated_before_the_limit() {
    let db = hub().await;
    let tx = db.db.begin().await.unwrap();
    // Task 1 (project 1): PR /1 pushed three times (newest at 50), PR /2 at
    // 40, its report at 30. Task 2 (project 1) and task 3 (project 2) have
    // outputs with the same names, and there are unowned ones.
    tx.conn().execute_batch(r#"
       INSERT INTO projects (id,name,max_parallel_tasks,created_at) VALUES (2,'Other',1,0);
       INSERT INTO agents(id,name,role) VALUES (99,'Engineer','engineer');
       INSERT INTO lanes(id,project_id,kind,task_id) VALUES(11,1,'task',1),(12,1,'task',2),(13,2,'task',3);
       INSERT INTO tasks(id,project_id,lane_id,agent_id,title,goal,origin,status,created_at)
        VALUES(1,1,11,99,'Mine','g','user','done',0),(2,1,12,99,'Sibling','g','user','done',0),
              (3,2,13,99,'Elsewhere','g','user','done',0);
       INSERT INTO memory_files(path,version,content,written_at,published_by_task) VALUES
         ('projects/1/notes/reports/weekly.md',1,'mine',30,1),
         ('projects/1/notes/reports/sibling.md',1,'theirs',60,2),
         ('projects/1/notes/reports/unowned.md',1,'nobody',60,NULL),
         ('projects/1/notes/reports/INDEX.md',1,'index',60,1),
         ('projects/1/notes/elsewhere.md',1,'not a report',60,1),
         ('projects/1/notes/reports/gone.md',1,'',60,1),
         ('projects/2/notes/reports/weekly.md',1,'other project',60,1);
       UPDATE memory_files SET deleted=1 WHERE path='projects/1/notes/reports/gone.md';
    "#).await.unwrap();
    let pr = |task: &str, project: i64, n: u32, at: i64| {
        format!(
            "INSERT INTO decisions(project_id,lane_id,task_id,tool,arguments,arguments_hash,kind,question,options,status,created_at,outcome)
             VALUES({project},1,{task},'publish_branch','{{}}','','input','?','[]','answered',{at},
               '{{\"performed\":true,\"pull_request\":\"https://github.com/example/app/pull/{n}\"}}');"
        )
    };
    let mut sql = String::new();
    for (task, project, n, at) in [
        ("1", 1, 1, 45),
        ("1", 1, 1, 50),
        ("1", 1, 1, 35),
        ("1", 1, 2, 40),
        ("2", 1, 3, 70),
        ("NULL", 1, 4, 70),
        ("1", 2, 5, 70),
    ] {
        sql.push_str(&pr(task, project, n, at));
    }
    tx.conn().execute_batch(&sql).await.unwrap();
    tx.commit().await.unwrap();

    let label = |o: &ProjectOutput| match &o.source {
        OutputSource::PullRequest(url) => url.rsplit('/').next().unwrap().to_owned(),
        OutputSource::Report(path) => path.clone(),
        OutputSource::Attachment { .. } => "image".to_owned(),
    };
    let rows = db.task_outputs(ProjectId(1), TaskId(1), 100).await.unwrap();
    assert_eq!(
        rows.iter().map(label).collect::<Vec<_>>(),
        ["1", "2", "project/notes/reports/weekly.md"]
    );
    assert_eq!(rows[0].at.as_millis(), 50);
    assert_eq!(rows[2].name, "weekly.md");
    assert!(rows.iter().all(|r| r.task == Some(TaskId(1))));
    // Repeated pushes of PR /1 do not crowd PR /2 out of a limit of two.
    assert_eq!(
        db.task_outputs(ProjectId(1), TaskId(1), 2)
            .await
            .unwrap()
            .iter()
            .map(label)
            .collect::<Vec<_>>(),
        ["1", "2"]
    );
    // The project-wide Outputs view is unchanged: every publication is listed.
    assert_eq!(
        db.project_outputs(ProjectId(1), "pull/1")
            .await
            .unwrap()
            .len(),
        3
    );
    // Other projects and tasks see only their own.
    assert_eq!(
        db.task_outputs(ProjectId(1), TaskId(2), 100)
            .await
            .unwrap()
            .iter()
            .map(label)
            .collect::<Vec<_>>(),
        ["3", "project/notes/reports/sibling.md"]
    );
    assert_eq!(
        db.task_outputs(ProjectId(2), TaskId(1), 100)
            .await
            .unwrap()
            .iter()
            .map(label)
            .collect::<Vec<_>>(),
        ["5", "project/notes/reports/weekly.md"]
    );
    assert!(
        db.task_outputs(ProjectId(2), TaskId(3), 100)
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn the_backfill_trusts_only_a_retained_first_version_of_a_never_deleted_file() {
    let db = hub().await;
    let tx = db.db.begin().await.unwrap();
    tx.conn().execute_batch(r#"
       INSERT INTO agents(id,name,role) VALUES (99,'Engineer','engineer');
       INSERT INTO lanes(id,project_id,kind,task_id) VALUES(11,1,'task',1),(12,1,'task',2);
       INSERT INTO tasks(id,project_id,lane_id,agent_id,title,goal,origin,status,created_at)
        VALUES(1,1,11,99,'A','g','user','done',0),(2,1,12,99,'B','g','user','done',0);
       INSERT INTO sessions(id,lane_id,status,created_at,last_active_at) VALUES(1,11,'open',0,0),(2,12,'open',0,0);
       INSERT INTO runs(id,lane_id,session_id,machine_id,lease_epoch,status,started_at,ended_at)
        VALUES(1,11,1,1,1,'committed',0,5),(2,12,2,1,1,'committed',6,10);
       INSERT INTO memory_files(path,version,content,written_by_run,written_at) VALUES
         ('projects/1/notes/reports/kept.md',2,'v2',2,10),
         ('projects/1/notes/reports/pruned.md',3,'v3',1,10),
         ('projects/1/notes/reports/recreated.md',3,'v3',2,10),
         ('projects/1/notes/reports/renamed.md',1,'v1',2,10);
       INSERT INTO memory_versions(path,version,content,deleted,written_by_run,written_at,written_by_call) VALUES
         ('projects/1/notes/reports/kept.md',1,'v1',0,1,0,'a1'),
         ('projects/1/notes/reports/kept.md',2,'v2',0,2,10,'b1'),
         ('projects/1/notes/reports/pruned.md',3,'v3',0,1,10,'a2'),
         ('projects/1/notes/reports/recreated.md',1,'v1',0,1,0,'a3'),
         ('projects/1/notes/reports/recreated.md',2,'',1,1,5,'a4'),
         ('projects/1/notes/reports/recreated.md',3,'v3',0,2,10,'b2'),
         -- Task 2 renamed the report of task 1 (call b3).
         ('projects/1/notes/reports/original.md',1,'v1',0,1,0,'a5'),
         ('projects/1/notes/reports/original.md',2,'',1,2,10,'b3'),
         ('projects/1/notes/reports/renamed.md',1,'v1',0,2,10,'b3');
       UPDATE memory_files SET published_by_task = NULL;
    "#).await.unwrap();
    tx.conn()
        .execute_batch(
            include_str!("../../migrations/0051_memory_file_publisher.sql")
                .split_once(";\n")
                .unwrap()
                .1,
        )
        .await
        .unwrap();
    tx.commit().await.unwrap();
    let rows = db.task_outputs(ProjectId(1), TaskId(1), 100).await.unwrap();
    assert_eq!(rows.len(), 1);
    assert!(
        matches!(&rows[0].source, OutputSource::Report(p) if p == "project/notes/reports/kept.md")
    );
    assert!(
        db.task_outputs(ProjectId(1), TaskId(2), 100)
            .await
            .unwrap()
            .is_empty()
    );
}

/// Usage by Routine before #942: every session with a run in the window seeded `RUN_USAGE`.
fn window_wide_routine_usage_sql() -> String {
    format!(
        "WITH scope AS (SELECT session_id FROM runs WHERE started_at BETWEEN ?1 AND ?2), {RUN_USAGE},
        {ROUTINE_FIRED}
        SELECT r.id, p.name,
          (SELECT json_group_array(f.timer) FROM fired f WHERE f.run_id=r.id),
          u.input, u.output, u.cost
        FROM runs r JOIN lanes l ON l.id=r.lane_id JOIN projects p ON p.id=l.project_id
        LEFT JOIN run_usage u ON u.run_id=r.id
        WHERE r.started_at BETWEEN ?1 AND ?2 AND r.id IN (SELECT run_id FROM fired)
        ORDER BY r.id DESC"
    )
}

/// Builds routine usage data as SQL: sessions on lane 1 of project 1, their runs and reports,
/// and the `timer_fired` events the runs consumed.
#[derive(Default)]
struct Routines {
    sql: String,
    event: i64,
}

impl Routines {
    fn new() -> Self {
        let mut r = Self::default();
        r.sql.push_str(
            "INSERT INTO projects (id,name,max_parallel_tasks,created_at) VALUES (2,'Other',1,0);
             INSERT INTO lanes(id,project_id,kind,task_id) VALUES(30,2,'lead',NULL);
             INSERT INTO timers(id,project_id,lane_id,category,due_at,instruction,status,created_by,fire_count,requested)
               VALUES(7,1,1,'schedule',0,'Check CI','active','user',0,1),
                     (8,1,1,'schedule',0,'Check mail','active','user',0,1),
                     (9,1,1,'schedule',0,'Weekly','active','user',0,1),
                     (10,1,1,'follow_up',0,'Look again','done','agent',0,1);\n",
        );
        r
    }

    /// A run of `session`, with its `finished` usage JSON when it reported one.
    fn run(&mut self, id: i64, session: i64, backend: &str, started: i64, usage: Option<&str>) {
        self.sql.push_str(&format!(
            "INSERT OR IGNORE INTO sessions(id,lane_id,status,created_at,last_active_at) VALUES({session},1,'open',0,0);
             INSERT INTO runs(id,lane_id,session_id,machine_id,lease_epoch,backend,status,started_at,ended_at)
               VALUES({id},1,{session},1,1,'{backend}','committed',{started},{started}+1);\n"
        ));
        if let Some(usage) = usage {
            self.sql.push_str(&format!(
                "INSERT INTO journal(run_id,seq,at,entry)
                   VALUES({id},1,{started},json_object('type','finished','usage',json('{usage}')));\n"
            ));
        }
    }

    /// `run` consumed a `timer_fired` event of `timer` in `category`, from `project`.
    fn fired(&mut self, run: i64, timer: i64, category: &str, project: i64) {
        self.event += 1;
        let (id, lane) = (self.event, if project == 1 { 1 } else { 30 });
        self.sql.push_str(&format!(
            "INSERT INTO events(id,project_id,lane_id,source,source_event_id,kind,payload,trust,requested,received_at,status)
               VALUES({id},{project},{lane},'timer','{timer}:{id}','timer_fired',
                 '{{\"timer_id\":{timer},\"category\":\"{category}\"}}','system',1,0,'done');
             INSERT INTO run_events(run_id,event_id) VALUES({run},{id});\n"
        ));
    }

    async fn build(self) -> HubDb {
        let db = hub().await;
        let tx = db.db.begin().await.unwrap();
        tx.conn().execute_batch(&self.sql).await.unwrap();
        tx.commit().await.unwrap();
        db
    }
}

async fn routine_usage_between(db: &HubDb, since: i64, now: i64) -> Vec<RoutineUsage> {
    db.routine_usage(Timestamp::from_millis(since), Timestamp::from_millis(now))
        .await
        .unwrap()
}

/// The sessions `scope` seeds `RUN_USAGE` with, and how many runs' reports it then reads.
async fn routine_scope(db: &HubDb, scope: &str, since: i64, now: i64) -> (Vec<i64>, i64) {
    let conn = db.db.reader().unwrap();
    let window = || params![since, now];
    let sessions = query_all(
        &conn,
        &format!("WITH {ROUTINE_FIRED}, {scope} SELECT session_id FROM scope ORDER BY 1"),
        window(),
        |row| Cols(row).i64(0),
    )
    .await
    .unwrap();
    let reports = query_one(
        &conn,
        &format!("WITH {ROUTINE_FIRED}, {scope}, {RUN_USAGE} SELECT count(*) FROM reports"),
        window(),
        |row| Cols(row).i64(0),
    )
    .await
    .unwrap();
    (sessions, reports)
}

const WINDOW_WIDE_SCOPE: &str =
    "scope AS (SELECT session_id FROM runs WHERE started_at BETWEEN ?1 AND ?2)";

#[tokio::test]
async fn routine_usage_matches_the_window_wide_query_on_mixed_sessions() {
    // A fixed pseudo-random mix of interactive, routine, shared, follow-up and other-project
    // runs over Claude and Codex sessions, with missing reports and restarted totals.
    let mut seed: u64 = 0x2545_f491_4f6c_dd1d;
    let mut next = |n: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % n
    };
    let mut data = Routines::new();
    let mut id = 0;
    for session in 1..=40 {
        let backend = if session % 2 == 0 { "codex" } else { "claude" };
        let (mut tokens, mut cost) = (0u64, 0.0f64);
        for step in 0..8 {
            id += 1;
            if next(6) == 0 {
                (tokens, cost) = (0, 0.0);
            }
            tokens += 10 + next(500);
            cost += (1 + next(40)) as f64 / 8.0;
            let usage = match next(10) {
                0 => None,
                1 => Some("{}".to_owned()),
                _ if backend == "codex" => Some(codex(tokens, tokens / 10)),
                _ => Some(claude(cost, tokens)),
            };
            data.run(id, session, backend, session + step * 50, usage.as_deref());
            match next(10) {
                0..=2 => data.fired(id, 7 + next(3) as i64, "schedule", 1),
                3 => {
                    data.fired(id, 7, "schedule", 1);
                    data.fired(id, 8, "schedule", 1);
                }
                4 => data.fired(id, 10, "follow_up", 1),
                5 => {
                    data.fired(id, 10, "follow_up", 1);
                    data.fired(id, 9, "schedule", 1);
                }
                6 => data.fired(id, 7, "schedule", 2),
                _ => {}
            }
        }
    }
    let db = data.build().await;
    let old = window_wide_routine_usage_sql();
    let mut nonempty = 0;
    for (since, now) in [
        (0, 1000),
        (0, 120),
        (100, 260),
        (151, 199),
        (300, 450),
        (900, 1000),
    ] {
        let new = routine_usage_between(&db, since, now).await;
        let before = db
            .routine_usage_from(
                &old,
                Timestamp::from_millis(since),
                Timestamp::from_millis(now),
            )
            .await
            .unwrap();
        assert_eq!(new, before, "window {since}..={now}");
        nonempty += usize::from(!new.is_empty());
    }
    assert!(nonempty >= 4, "the windows hold routine runs");
    let all = routine_usage_between(&db, 0, 1000).await;
    assert!(all.iter().any(|u| u.shared()), "a shared bucket");
    assert!(
        all.iter().any(|u| u.token_reports < u.runs),
        "a run with no report"
    );
}

#[tokio::test]
async fn a_routine_run_counts_from_an_earlier_interactive_or_out_of_window_report() {
    let mut data = Routines::new();
    // Codex session 1: an interactive run before the window, then a routine run in it.
    data.run(1, 1, "codex", 10, Some(&codex(100, 10)));
    data.run(2, 1, "codex", 60, Some(&codex(250, 25)));
    data.fired(2, 7, "schedule", 1);
    // Claude session 2: an interactive run in the window, then a routine run.
    data.run(3, 2, "claude", 55, Some(&claude(0.5, 1)));
    data.run(4, 2, "claude", 65, Some(&claude(0.75, 2)));
    data.fired(4, 8, "schedule", 1);
    // Codex session 3 restarted lower: its routine run counts its whole total.
    data.run(5, 3, "codex", 20, Some(&codex(300, 30)));
    data.run(6, 3, "codex", 70, Some(&codex(50, 5)));
    data.fired(6, 9, "schedule", 1);
    // Claude session 4's cost restarted lower too, before the window.
    data.run(7, 4, "claude", 30, Some(&claude(2.0, 1)));
    data.run(8, 4, "claude", 80, Some(&claude(0.25, 1)));
    data.fired(8, 9, "schedule", 1);
    let db = data.build().await;
    let usage = routine_usage_between(&db, 50, 100).await;
    let row = |timer: i64| {
        usage
            .iter()
            .find(|u| u.routines == [TimerId(timer)])
            .unwrap()
    };
    assert_eq!((row(7).runs, row(7).tokens), (1, 150 + 15));
    assert_eq!(row(8).runs, 1);
    assert!((row(8).cost - 0.25).abs() < 1e-9, "{}", row(8).cost);
    // Claude tokens are per run: 2 new + 100 read + 10 written + 1 output.
    assert_eq!(row(8).tokens, 113);
    assert_eq!(
        (row(9).runs, row(9).tokens, row(9).cost_reports),
        (2, 55 + 112, 1)
    );
    assert!((row(9).cost - 0.25).abs() < 1e-9, "{}", row(9).cost);
    let before = db
        .routine_usage_from(
            &window_wide_routine_usage_sql(),
            Timestamp::from_millis(50),
            Timestamp::from_millis(100),
        )
        .await
        .unwrap();
    assert_eq!(usage, before);
}

#[tokio::test]
async fn a_follow_up_alone_makes_no_session_eligible_and_a_two_event_run_counts_once() {
    let mut data = Routines::new();
    data.run(1, 1, "claude", 60, Some(&claude(0.5, 1)));
    data.fired(1, 10, "follow_up", 1);
    // A routine event of another project doesn't count either.
    data.run(2, 2, "claude", 60, Some(&claude(0.5, 1)));
    data.fired(2, 7, "schedule", 2);
    data.run(3, 3, "codex", 70, Some(&codex(100, 10)));
    data.fired(3, 7, "schedule", 1);
    data.fired(3, 8, "schedule", 1);
    data.fired(3, 10, "follow_up", 1);
    let db = data.build().await;
    assert_eq!(
        routine_scope(&db, ROUTINE_SCOPE, 50, 100).await,
        (vec![3], 1),
        "only the routine run's session, once"
    );
    let usage = routine_usage_between(&db, 50, 100).await;
    assert_eq!(usage.len(), 1);
    assert_eq!(usage[0].routines, [TimerId(7), TimerId(8)]);
    assert_eq!(
        (usage[0].runs, usage[0].tokens, usage[0].run_ids.clone()),
        (1, 110, vec![RunId(3)])
    );
}

/// `unrelated` task sessions of `runs` reported runs each, then `routine` sessions with one
/// interactive run and one routine run each, all before time 10_000.
fn many_unrelated_sessions(unrelated: i64, routine: i64, runs: i64) -> Routines {
    let mut data = Routines::new();
    let mut id = 0;
    for session in 1..=unrelated + routine {
        let is_routine = session > unrelated;
        let count = if is_routine { 2 } else { runs };
        for step in 0..count {
            id += 1;
            let usage = codex(100 * (step as u64 + 1), 10 * (step as u64 + 1));
            data.run(id, session, "codex", 100 + step, Some(&usage));
            if is_routine && step == 1 {
                data.fired(id, 7 + session % 3, "schedule", 1);
            }
        }
    }
    data
}

#[tokio::test]
async fn unrelated_task_sessions_no_longer_seed_routine_usage() {
    let (unrelated, routine, runs) = (200, 3, 5);
    let db = many_unrelated_sessions(unrelated, routine, runs)
        .build()
        .await;
    let routine_sessions: Vec<i64> = (unrelated + 1..=unrelated + routine).collect();
    // The window holds every run: before #942 every session was read.
    let (sessions, reports) = routine_scope(&db, WINDOW_WIDE_SCOPE, 0, 1000).await;
    assert_eq!(
        (sessions.len() as i64, reports),
        (
            unrelated * runs + routine * 2,
            unrelated * runs + routine * 2
        ),
        "the window-wide scope names a session once per run and reads every report"
    );
    assert_eq!(
        routine_scope(&db, ROUTINE_SCOPE, 0, 1000).await,
        (routine_sessions, routine * 2),
        "only the routine sessions, with their earlier interactive runs"
    );
    // A window with task runs but no routine run reads nothing; before, it read every run of
    // each session that ran in it.
    let (_, before) = routine_scope(&db, WINDOW_WIDE_SCOPE, 100, 100).await;
    assert_eq!(before, unrelated * runs + routine * 2);
    assert_eq!(
        routine_scope(&db, ROUTINE_SCOPE, 100, 100).await,
        (vec![], 0)
    );
    assert!(routine_usage_between(&db, 100, 100).await.is_empty());
    let usage = routine_usage_between(&db, 0, 1000).await;
    assert_eq!(usage.iter().map(|u| u.runs).sum::<u64>(), routine as u64);
    assert!(usage.iter().all(|u| u.tokens == u.runs * 110));
}

/// Times both queries on synthetic data. Run with
/// `forge test -p threadlane-store --filter routine_usage_benchmark -- --ignored --nocapture`.
#[tokio::test]
#[ignore = "benchmark"]
async fn routine_usage_benchmark() {
    let (unrelated, routine, runs) = (
        env_i64("ROUTINE_BENCH_UNRELATED", 2000),
        env_i64("ROUTINE_BENCH_ROUTINE", 5),
        env_i64("ROUTINE_BENCH_RUNS", 5),
    );
    let db = many_unrelated_sessions(unrelated, routine, runs)
        .build()
        .await;
    let old = window_wide_routine_usage_sql();
    let new = routine_usage_sql();
    for (label, since, now) in [
        ("routine window", 0, 1000),
        ("empty-routine window", 100, 100),
    ] {
        for (name, sql) in [("window-wide", &old), ("routine-only", &new)] {
            let mut times = Vec::new();
            let mut result = Vec::new();
            for _ in 0..7 {
                let start = std::time::Instant::now();
                result = db
                    .routine_usage_from(
                        sql,
                        Timestamp::from_millis(since),
                        Timestamp::from_millis(now),
                    )
                    .await
                    .unwrap();
                times.push(start.elapsed());
            }
            times.sort();
            println!(
                "{unrelated} unrelated x {runs} runs, {routine} routine sessions, {label}, {name}: \
                 median {:?} (min {:?}, max {:?}), {} buckets",
                times[3],
                times[0],
                times[6],
                result.len()
            );
        }
    }
}

fn env_i64(name: &str, default: i64) -> i64 {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}
