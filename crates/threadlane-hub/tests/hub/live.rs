//! The live run-status channel (#857): run starts, steps and ends pushed
//! over a long poll, kept in memory only, with a snapshot on reconnect.

use std::sync::Arc;
use std::time::Duration;

use serde_json::json;
use threadlane_core::client::HubApi;
use threadlane_core::live::{LiveCursor, LiveRunEvent, LiveRunUpdate, LiveRuns};
use threadlane_core::model::{JournalEntry, LaneKind};
use threadlane_core::runtime::NoHooks;
use threadlane_core::time::Clock;
use threadlane_hub::HubSettings;

use crate::common::{TestHub, begin, eventually};

async fn live(api: &Arc<dyn HubApi>, after: Option<LiveCursor>) -> LiveRunUpdate {
    api.live_runs(after, Duration::ZERO, true).await.unwrap()
}

fn entry(
    run: threadlane_core::ids::RunId,
    seq: i64,
    hub: &TestHub,
    entry: serde_json::Value,
) -> JournalEntry {
    JournalEntry {
        run_id: run,
        seq,
        at: hub.clock.now(),
        entry,
    }
}

#[tokio::test]
async fn a_follower_sees_a_lead_start_step_and_end_in_order() {
    let hub = TestHub::start().await;
    hub.hello().await;
    let mut follower = LiveRuns::default();
    let first = live(&hub.api, None).await;
    assert_eq!(first.snapshot, Some(Vec::new()), "nothing runs yet");
    assert!(follower.apply(first));

    hub.send("m-1", "Check the code").await;
    let (lease, run) = begin(&*hub.link).await;
    hub.link
        .append(
            &lease,
            &[
                entry(run.run_id, 1, &hub, json!({"type": "thinking"})),
                entry(
                    run.run_id,
                    2,
                    &hub,
                    json!({"type": "tool_use", "name": "list_tasks", "input": {}}),
                ),
            ],
        )
        .await
        .unwrap();
    hub.link.complete(&lease, run.run_id, None).await.unwrap();

    let update = live(&hub.api, follower.cursor()).await;
    assert!(update.snapshot.is_none(), "events, not a snapshot");
    let kinds: Vec<_> = update
        .events
        .iter()
        .map(|event| match event {
            LiveRunEvent::RunStarted { run } => format!("started {}", run.project),
            LiveRunEvent::RunStep { step, .. } => format!("step {}", step.description),
            LiveRunEvent::RunEnded { .. } => "ended".to_owned(),
            other => format!("{other:?}"),
        })
        .collect();
    assert_eq!(
        kinds,
        ["started General", "step Called list_tasks", "ended"],
        "one step per append: only the newest"
    );
    let LiveRunEvent::RunStarted { run: started } = &update.events[0] else {
        unreachable!()
    };
    assert_eq!(started.lane_kind, LaneKind::Lead);
    assert_eq!(started.run_id, run.run_id);
    assert!(follower.apply(update));
    assert!(follower.lead("General").is_none(), "the run ended");
}

#[tokio::test]
async fn a_long_poll_returns_as_soon_as_a_run_starts() {
    let hub = TestHub::start().await;
    hub.hello().await;
    let start = hub.clock.now();
    let cursor = live(&hub.api, None).await.cursor;
    let api = hub.api.clone();
    let waiting = tokio::spawn(async move {
        api.live_runs(Some(cursor), Duration::from_secs(60), true)
            .await
    });
    let clock = hub.clock.clone();
    eventually("the follower waits", || {
        let clock = clock.clone();
        async move { clock.sleepers() >= 1 }
    })
    .await;
    assert!(!waiting.is_finished());

    hub.send("m-1", "ping").await;
    let (_lease, run) = begin(&*hub.link).await;
    let update = waiting.await.unwrap().unwrap();
    assert!(matches!(
        update.events.as_slice(),
        [LiveRunEvent::RunStarted { run: started }] if started.run_id == run.run_id
    ));
    assert_eq!(hub.clock.now(), start, "no time passed");

    // Nothing more happens: the wait runs out with no events.
    let api = hub.api.clone();
    let quiet = tokio::spawn(async move {
        api.live_runs(Some(update.cursor), Duration::from_secs(30), true)
            .await
    });
    let clock = hub.clock.clone();
    eventually("the follower waits again", || {
        let clock = clock.clone();
        async move { clock.sleepers() >= 1 }
    })
    .await;
    hub.clock.advance(Duration::from_secs(30));
    let quiet = quiet.await.unwrap().unwrap();
    assert!(quiet.events.is_empty() && quiet.snapshot.is_none());
    assert_eq!(quiet.cursor, update.cursor);
}

#[tokio::test]
async fn a_reconnect_after_a_restart_shows_the_current_state_only() {
    let hub = TestHub::start().await;
    hub.hello().await;
    let cursor = live(&hub.api, None).await.cursor;
    hub.send("m-1", "Check the code").await;
    let (lease, run) = begin(&*hub.link).await;
    hub.link
        .append(
            &lease,
            &[entry(
                run.run_id,
                1,
                &hub,
                json!({"type": "tool_use", "name": "Read", "input": {"file_path": "a.rs"}}),
            )],
        )
        .await
        .unwrap();

    // The hub restarts while the run goes on: the old log is gone, and the
    // follower's cursor is from another process.
    let fresh = hub.restart(Arc::new(NoHooks)).await;
    let update = live(&fresh.api, Some(cursor)).await;
    assert!(update.events.is_empty(), "no old transient states replayed");
    let snapshot = update.snapshot.expect("a snapshot");
    let [active] = snapshot.as_slice() else {
        panic!("{snapshot:?}")
    };
    assert_eq!(active.run_id, run.run_id);
    assert_eq!(active.project, "General");
    assert_eq!(
        active
            .latest_step
            .as_ref()
            .map(|step| step.description.as_str()),
        Some("Called Read · a.rs"),
        "the latest step is read from the run's own journal"
    );

    // Its lease runs out without the run ending: the sweep ends it live.
    let cursor = update.cursor;
    hub.clock
        .advance(HubSettings::default().lease_ttl + Duration::from_secs(1));
    fresh.core.sweep_once().await.unwrap();
    let ended = live(&fresh.api, Some(cursor)).await;
    assert!(matches!(
        ended.events.as_slice(),
        [LiveRunEvent::RunEnded { run_id, .. }] if *run_id == run.run_id
    ));
}

#[tokio::test]
async fn a_failed_or_stopped_run_ends_for_followers() {
    let hub = TestHub::start().await;
    hub.hello().await;
    let mut follower = LiveRuns::default();
    follower.apply(live(&hub.api, None).await);
    hub.send("m-1", "Check the code").await;
    let (lease, run) = begin(&*hub.link).await;
    assert!(follower.apply(live(&hub.api, follower.cursor()).await));
    assert!(follower.lead("General").is_some());
    hub.link
        .fail(
            &lease,
            run.run_id,
            &threadlane_core::link::RunFailure::Error {
                message: "boom".to_owned(),
            },
        )
        .await
        .unwrap();
    assert!(follower.apply(live(&hub.api, follower.cursor()).await));
    assert!(follower.lead("General").is_none());
}

async fn stream_replies(hub: &TestHub, on: bool) {
    use threadlane_core::client::{OrgReply, OrgRequest};
    let reply = hub
        .api
        .org(OrgRequest::SetReplyStreaming { on })
        .await
        .unwrap();
    assert!(matches!(reply, OrgReply::ReplyStreaming { on: set } if set == on));
}

fn drafts(update: &LiveRunUpdate) -> Vec<String> {
    update
        .events
        .iter()
        .map(|event| match event {
            LiveRunEvent::RunStarted { .. } => "started".to_owned(),
            LiveRunEvent::RunStep { .. } => "step".to_owned(),
            LiveRunEvent::RunEnded { .. } => "ended".to_owned(),
            LiveRunEvent::ReplyDraft { text, .. } => format!("draft {text:?}"),
            other => format!("{other:?}"),
        })
        .collect()
}

#[tokio::test]
async fn a_streamed_reply_is_shown_live_and_only_the_final_reply_is_stored() {
    let hub = TestHub::start().await;
    hub.hello().await;
    stream_replies(&hub, true).await;
    let cursor = live(&hub.api, None).await.cursor;
    hub.send("m-1", "What is 2 + 2?").await;
    let (lease, run) = begin(&*hub.link).await;
    assert!(run.stream_reply, "a lead answering you streams");

    for text in ["The ans", "The answer is 4."] {
        hub.link
            .reply_draft(&lease, run.run_id, text, None)
            .await
            .unwrap();
    }
    // A follower that connects now gets the draft in its snapshot.
    let snapshot = live(&hub.api, None).await.snapshot.unwrap();
    assert_eq!(snapshot[0].reply_draft.as_deref(), Some("The answer is 4."));
    // Nothing of it is stored.
    assert_eq!(
        hub.db.latest_journal_entry(run.run_id, None).await.unwrap(),
        None,
        "no journal row per draft"
    );

    hub.link
        .complete(&lease, run.run_id, Some("The answer is 4."))
        .await
        .unwrap();
    let update = live(&hub.api, Some(cursor)).await;
    assert_eq!(
        drafts(&update),
        [
            "started",
            "draft \"The ans\"",
            "draft \"The answer is 4.\"",
            "ended"
        ],
        "a delivered reply's draft is not withdrawn: the message replaces it"
    );
    hub.core.dispatch_once().await.unwrap();
    let feed = hub.feed().await;
    let [reply] = feed.as_slice() else {
        panic!("{feed:?}")
    };
    assert_eq!(reply.message.body["text"], "The answer is 4.");
    assert_eq!(reply.message.run_id, Some(run.run_id));
}

#[tokio::test]
async fn a_reply_sent_with_send_message_keeps_its_draft_until_the_message_arrives() {
    let hub = TestHub::start().await;
    hub.hello().await;
    stream_replies(&hub, true).await;
    hub.send("m-1", "What is 2 + 2?").await;
    let (lease, run) = begin(&*hub.link).await;
    assert!(run.stream_reply);
    let cursor = live(&hub.api, None).await.cursor;
    // The runner streams the send_message text as it is written.
    hub.link
        .reply_draft(&lease, run.run_id, "The answer is 4.", None)
        .await
        .unwrap();
    hub.link
        .call_tool(
            &lease,
            run.run_id,
            Some("toolu_1"),
            "send_message",
            &json!({"text": "The answer is 4."}),
        )
        .await
        .unwrap();
    hub.link.complete(&lease, run.run_id, None).await.unwrap();
    let update = live(&hub.api, Some(cursor)).await;
    let shown = drafts(&update);
    assert!(
        shown.contains(&"draft \"The answer is 4.\"".to_owned()),
        "{shown:?}"
    );
    assert!(
        !shown.contains(&"draft \"\"".to_owned()),
        "the sent reply's draft is not withdrawn: {shown:?}"
    );
    assert_eq!(shown.last().map(String::as_str), Some("ended"));
    hub.core.dispatch_once().await.unwrap();
    let feed = hub.feed().await;
    let [reply] = feed.as_slice() else {
        panic!("{feed:?}")
    };
    assert_eq!(reply.message.body["text"], "The answer is 4.");
    assert_eq!(reply.message.run_id, Some(run.run_id));
}

#[tokio::test]
async fn a_draft_is_withdrawn_when_the_run_ends_without_that_reply() {
    let hub = TestHub::start().await;
    hub.hello().await;
    stream_replies(&hub, true).await;
    hub.send("m-1", "Anything new?").await;
    let (lease, run) = begin(&*hub.link).await;
    let cursor = live(&hub.api, None).await.cursor;
    hub.link
        .reply_draft(&lease, run.run_id, "Let me look", None)
        .await
        .unwrap();
    // The run ends with no reply (as after stay_silent): the draft goes.
    hub.link.complete(&lease, run.run_id, None).await.unwrap();
    let update = live(&hub.api, Some(cursor)).await;
    assert_eq!(
        drafts(&update),
        ["draft \"Let me look\"", "draft \"\"", "ended"]
    );
    hub.core.dispatch_once().await.unwrap();
    assert!(hub.feed().await.is_empty());

    // A draft after the end is ignored.
    hub.link
        .reply_draft(&lease, run.run_id, "late", None)
        .await
        .unwrap();
    assert!(live(&hub.api, Some(update.cursor)).await.events.is_empty());
}

#[tokio::test]
async fn a_draft_is_withdrawn_when_pacing_closes_while_the_run_writes() {
    use threadlane_core::client::OrgRequest;
    use threadlane_core::model::{Pacing, QuietHours};
    let hub = TestHub::start().await;
    hub.hello().await;
    stream_replies(&hub, true).await;
    hub.send("m-1", "What is 2 + 2?").await;
    let (lease, run) = begin(&*hub.link).await;
    assert!(run.stream_reply);
    let cursor = live(&hub.api, None).await.cursor;
    hub.link
        .reply_draft(&lease, run.run_id, "The ans", None)
        .await
        .unwrap();
    // Quiet hours start mid-run (the fake clock is at midnight UTC).
    hub.api
        .org(OrgRequest::SetPacing {
            pacing: Pacing {
                quiet: Some(QuietHours {
                    start_minute: 0,
                    end_minute: 60,
                    time_zone: "UTC".to_owned(),
                }),
                ..Pacing::default()
            },
        })
        .await
        .unwrap();
    hub.link
        .reply_draft(&lease, run.run_id, "The answer is 4.", None)
        .await
        .unwrap();
    hub.link
        .complete(&lease, run.run_id, Some("The answer is 4."))
        .await
        .unwrap();
    let update = live(&hub.api, Some(cursor)).await;
    assert_eq!(
        drafts(&update),
        ["draft \"\"", "draft \"\"", "ended"],
        "a held reply is not shown, while written, after the run, or replayed"
    );
}

async fn quiet_now(hub: &TestHub) {
    use threadlane_core::client::OrgRequest;
    use threadlane_core::model::{Pacing, QuietHours};
    // The fake clock is at midnight UTC.
    hub.api
        .org(OrgRequest::SetPacing {
            pacing: Pacing {
                quiet: Some(QuietHours {
                    start_minute: 0,
                    end_minute: 60,
                    time_zone: "UTC".to_owned(),
                }),
                ..Pacing::default()
            },
        })
        .await
        .unwrap();
}

#[tokio::test]
async fn a_reconnect_during_a_hold_gets_no_draft_before_the_next_one_is_written() {
    let hub = TestHub::start().await;
    hub.hello().await;
    stream_replies(&hub, true).await;
    hub.send("m-1", "What is 2 + 2?").await;
    let (lease, run) = begin(&*hub.link).await;
    assert!(run.stream_reply);
    let cursor = live(&hub.api, None).await.cursor;
    hub.link
        .reply_draft(&lease, run.run_id, "The ans", None)
        .await
        .unwrap();
    quiet_now(&hub).await;
    // No backend event since: the follower that reconnects now must not
    // see the held reply, nor one replaying the log.
    let snapshot = live(&hub.api, None).await.snapshot.unwrap();
    assert_eq!(snapshot.len(), 1);
    assert_eq!(snapshot[0].reply_draft, None, "{snapshot:?}");
    let update = live(&hub.api, Some(cursor)).await;
    assert_eq!(
        drafts(&update),
        ["draft \"\"", "draft \"\""],
        "the held text is struck from the replay; its withdrawal stays"
    );
}

#[tokio::test]
async fn a_waiting_follower_is_woken_when_a_hold_takes_effect() {
    use threadlane_core::client::OrgRequest;
    use threadlane_core::model::{Pacing, QuietHours};
    let hub = TestHub::start().await;
    hub.hello().await;
    stream_replies(&hub, true).await;
    hub.send("m-1", "What is 2 + 2?").await;
    let (lease, run) = begin(&*hub.link).await;
    hub.link
        .reply_draft(&lease, run.run_id, "The ans", None)
        .await
        .unwrap();
    let poll = |after| {
        let api = Arc::clone(&hub.api);
        tokio::spawn(async move {
            api.live_runs(Some(after), Duration::from_secs(25), true)
                .await
                .unwrap()
        })
    };
    let shown = live(&hub.api, None).await.cursor;

    // The settings change with no backend output since: the waiting poll
    // answers with the withdrawal at once, not after its 25 seconds.
    let waiting = poll(shown);
    tokio::task::yield_now().await;
    quiet_now(&hub).await;
    let update = tokio::time::timeout(Duration::from_secs(5), waiting)
        .await
        .expect("woken by the hold")
        .unwrap();
    assert_eq!(drafts(&update), ["draft \"\""]);

    // Quiet hours that start on their own, a minute from now, wake it too.
    hub.api
        .org(OrgRequest::SetPacing {
            pacing: Pacing {
                quiet: Some(QuietHours {
                    start_minute: 1,
                    end_minute: 60,
                    time_zone: "UTC".to_owned(),
                }),
                ..Pacing::default()
            },
        })
        .await
        .unwrap();
    hub.link
        .reply_draft(&lease, run.run_id, "The answer", None)
        .await
        .unwrap();
    let shown = live(&hub.api, Some(update.cursor)).await;
    assert_eq!(drafts(&shown), ["draft \"The answer\""]);
    let waiting = poll(shown.cursor);
    eventually("the poll waits", || async { hub.clock.sleepers() > 0 }).await;
    hub.clock.advance(Duration::from_secs(60));
    let update = tokio::time::timeout(Duration::from_secs(5), waiting)
        .await
        .expect("woken when quiet hours start")
        .unwrap();
    assert_eq!(drafts(&update), ["draft \"\""]);
}

#[tokio::test]
async fn a_low_reply_held_for_a_digest_does_not_stream() {
    use threadlane_core::client::OrgRequest;
    use threadlane_core::model::{Pacing, Urgency};
    let hub = TestHub::start().await;
    hub.hello().await;
    stream_replies(&hub, true).await;
    hub.api
        .org(OrgRequest::SetPacing {
            pacing: Pacing {
                digest_minutes: Some(10),
                ..Pacing::default()
            },
        })
        .await
        .unwrap();
    hub.send("m-1", "Anything new?").await;
    let (lease, run) = begin(&*hub.link).await;
    assert!(
        run.stream_reply,
        "a normal reply still streams under a digest"
    );
    let cursor = live(&hub.api, None).await.cursor;
    // Plain text is a normal reply: it shows.
    hub.link
        .reply_draft(&lease, run.run_id, "Let me", Some(Urgency::Normal))
        .await
        .unwrap();
    // A send_message call whose urgency is not written yet may be low:
    // hidden, and what showed is struck.
    hub.link
        .reply_draft(&lease, run.run_id, "Nothing urgent", None)
        .await
        .unwrap();
    hub.link
        .reply_draft(&lease, run.run_id, "Nothing urgent.", Some(Urgency::Low))
        .await
        .unwrap();
    hub.link
        .call_tool(
            &lease,
            run.run_id,
            Some("toolu_1"),
            "send_message",
            &json!({"text": "Nothing urgent.", "urgency": "low"}),
        )
        .await
        .unwrap();
    hub.link
        .reply_draft(&lease, run.run_id, "Nothing urgent.", Some(Urgency::Low))
        .await
        .unwrap();
    hub.link.complete(&lease, run.run_id, None).await.unwrap();
    let update = live(&hub.api, Some(cursor)).await;
    assert!(
        drafts(&update)
            .iter()
            .all(|shown| !shown.starts_with("draft") || shown == "draft \"\""),
        "{:?}",
        drafts(&update)
    );
    assert_eq!(drafts(&update).last().map(String::as_str), Some("ended"));
    hub.core.dispatch_once().await.unwrap();
    assert!(hub.feed().await.is_empty(), "held for the digest");
    hub.clock.advance(Duration::from_secs(10 * 60));
    hub.core.dispatch_once().await.unwrap();
    let feed = hub.feed().await;
    let [reply] = feed.as_slice() else {
        panic!("{feed:?}")
    };
    assert_eq!(reply.message.body["text"], "Nothing urgent.");
}

#[tokio::test]
async fn a_follower_from_before_drafts_is_never_sent_one() {
    let hub = TestHub::start().await;
    hub.hello().await;
    stream_replies(&hub, true).await;
    hub.send("m-1", "What is 2 + 2?").await;
    let (lease, run) = begin(&*hub.link).await;
    let old = |after| {
        let api = Arc::clone(&hub.api);
        async move { api.live_runs(after, Duration::ZERO, false).await.unwrap() }
    };
    let cursor = old(None).await.cursor;
    hub.link
        .reply_draft(&lease, run.run_id, "The answer is 4.", None)
        .await
        .unwrap();
    let snapshot = old(None).await.snapshot.unwrap();
    assert_eq!(snapshot[0].reply_draft, None);
    hub.link.complete(&lease, run.run_id, None).await.unwrap();
    let update = old(Some(cursor)).await;
    assert_eq!(drafts(&update), ["ended"]);
    // What it gets is what a client from before drafts could read: the
    // event types it knew, as the previous definition parses them.
    let wire = serde_json::to_value(&update).unwrap();
    for event in wire["events"].as_array().unwrap() {
        assert_ne!(event["event"], "reply_draft", "{event}");
    }
}

#[tokio::test]
async fn replies_stream_only_when_turned_on_and_not_while_pacing_holds_them() {
    use threadlane_core::client::OrgRequest;
    use threadlane_core::model::{Pacing, QuietHours};
    let hub = TestHub::start().await;
    hub.hello().await;

    // Off by default.
    hub.send("m-1", "one").await;
    let (lease, run) = begin(&*hub.link).await;
    assert!(!run.stream_reply);
    hub.link.complete(&lease, run.run_id, None).await.unwrap();
    hub.link.release(&lease).await.unwrap();

    // On, but quiet hours hold messages now (the fake clock starts at
    // midnight UTC).
    stream_replies(&hub, true).await;
    hub.api
        .org(OrgRequest::SetPacing {
            pacing: Pacing {
                quiet: Some(QuietHours {
                    start_minute: 0,
                    end_minute: 60,
                    time_zone: "UTC".to_owned(),
                }),
                ..Pacing::default()
            },
        })
        .await
        .unwrap();
    hub.send("m-2", "two").await;
    let (lease, run) = begin(&*hub.link).await;
    assert!(!run.stream_reply, "a held reply must not show early");
    hub.link.complete(&lease, run.run_id, None).await.unwrap();
    hub.link.release(&lease).await.unwrap();

    hub.api
        .org(OrgRequest::SetPacing {
            pacing: Pacing::default(),
        })
        .await
        .unwrap();
    hub.send("m-3", "three").await;
    let (_lease, run) = begin(&*hub.link).await;
    assert!(run.stream_reply);
}

#[tokio::test]
async fn only_a_claude_lead_streams_its_reply() {
    use threadlane_core::backend::{Probe, encode_backends};
    use threadlane_core::model::BackendKind;
    let hub = TestHub::start().await;
    // The machine has only Codex, whose text arrives as journaled
    // fragments, not ephemeral deltas.
    let mut report = crate::common::usable_report();
    report.backends = encode_backends(&[(
        BackendKind::Codex,
        Probe {
            installed: true,
            version: Some("1.0.0".into()),
            logged_in: true,
            account_label: Some("me@example.com".into()),
            usage: Vec::new(),
        },
    )]);
    hub.link.hello(&report).await.unwrap();
    stream_replies(&hub, true).await;
    hub.send("m-1", "What is 2 + 2?").await;
    let (_lease, run) = begin(&*hub.link).await;
    assert_eq!(run.backend, BackendKind::Codex);
    assert!(!run.stream_reply);
}

#[tokio::test]
async fn a_lead_run_announces_the_tasks_it_creates_and_what_it_asks_mid_run() {
    use threadlane_core::live::LiveAct;
    use threadlane_core::model::{Mode, NewAgent, NewBinding};
    use threadlane_core::store::OrgStore;
    let hub = TestHub::start().await;
    hub.hello().await;
    let agent = hub
        .db
        .create_agent(&NewAgent::named("Backend Developer", "backend"))
        .await
        .unwrap();
    hub.db
        .bind(&NewBinding {
            project_id: hub.general().await.id,
            agent_id: agent.id,
            mode: Some(Mode::OnRequest),
            is_lead: false,
            max_parallel: 1,
        })
        .await
        .unwrap();
    let mut follower = LiveRuns::default();
    follower.apply(live(&hub.api, None).await);
    hub.send("m-1", "Fix the login page").await;
    let (lease, run) = begin(&*hub.link).await;
    assert!(follower.apply(live(&hub.api, follower.cursor()).await));

    let created = hub
        .link
        .call_tool(
            &lease,
            run.run_id,
            Some("toolu_1"),
            "create_task",
            &json!({"title": "Fix login", "goal": "Login works", "agent": "Backend Developer"}),
        )
        .await
        .unwrap();
    assert_eq!(created["task_id"], "T-0001");
    // Before the run ends, the follower already holds a card for the task.
    let update = live(&hub.api, follower.cursor()).await;
    let task_act = LiveAct::TaskCreated {
        task_id: threadlane_core::ids::TaskId(1),
        title: "Fix login".to_owned(),
        agent: "Backend Developer".to_owned(),
    };
    assert!(
        matches!(
            update.events.as_slice(),
            [LiveRunEvent::RunStep { step, act: Some(act), .. }]
                if *act == task_act && step.description == "Created T-0001: Fix login"
        ),
        "{update:?}"
    );
    assert!(follower.apply(update));
    // Repeating the call announces nothing new.
    hub.link
        .call_tool(
            &lease,
            run.run_id,
            Some("toolu_1"),
            "create_task",
            &json!({"title": "Fix login", "goal": "Login works", "agent": "Backend Developer"}),
        )
        .await
        .unwrap();
    let asked = hub
        .link
        .call_tool(
            &lease,
            run.run_id,
            Some("toolu_2"),
            "ask_user",
            &json!({"question": "Ship it today?", "options": ["Yes", "No"]}),
        )
        .await;
    assert!(
        matches!(asked, Err(threadlane_core::tools::ToolError::WaitingOnYou)),
        "{asked:?}"
    );
    let update = live(&hub.api, follower.cursor()).await;
    let [
        LiveRunEvent::RunStep {
            act: Some(LiveAct::DecisionOpened { question, .. }),
            ..
        },
    ] = update.events.as_slice()
    else {
        panic!("one decision act: {update:?}")
    };
    assert_eq!(question, "Ship it today?");
    assert!(follower.apply(update));
    let held = follower.lead("General").unwrap().acts.clone();
    assert_eq!(held.len(), 2);

    // A follower that reconnects mid-run reads the same cards from the
    // database, in the order they happened.
    let fresh = hub.restart(Arc::new(NoHooks)).await;
    let snapshot = live(&fresh.api, None).await.snapshot.expect("a snapshot");
    let [active] = snapshot.as_slice() else {
        panic!("{snapshot:?}")
    };
    assert_eq!(active.acts, held);
}
