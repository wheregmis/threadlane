//! The long-running loop: `Runner::run` (docs/milestone-1.md §8).

use std::time::Duration;

use threadlane_core::backend::{AgentBackend, encode_backends};
use threadlane_core::model::{BackendKind, Lease};
use threadlane_core::runtime::Killed;
use threadlane_core::runtime::steps::runner;
use threadlane_runner::RunnerError;
use threadlane_testkit::{CrashPlan, Script, ScriptStep};

use crate::support::{
    Call, HEARTBEAT, Harness, LANE, POLL, assignment, eventually, is_fail, is_release,
    is_request_work, lease, run, settle,
};

const HOUR: Duration = Duration::from_secs(3_600);

/// Grants `lanes`, each with one run that hangs until it is stopped.
fn hanging_lanes(h: &Harness, lanes: &[i64]) {
    for (index, &lane) in lanes.iter().enumerate() {
        h.link.grant(lease(lane));
        let run_id = 11 + i64::try_from(index).expect("few lanes");
        h.link.push_begin(Ok(run(assignment(run_id))));
    }
    h.backend
        .scripted
        .set_default(Script::new().then(ScriptStep::Hang));
}

fn heartbeats(h: &Harness) -> Vec<Call> {
    h.calls()
        .into_iter()
        .filter(|call| matches!(call, Call::Heartbeat { .. }))
        .collect()
}

fn releases(h: &Harness) -> Vec<Lease> {
    h.calls()
        .into_iter()
        .filter_map(|call| match call {
            Call::Release { lease } => Some(lease),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn hello_reports_backends_capabilities_and_load() {
    let h = Harness::new();
    h.runner.hello().await.expect("hello");

    let probe = h.backend.scripted.probe().await.expect("probe");
    let reports = h.link.reports();
    assert_eq!(reports.len(), 1);
    let report = &reports[0];
    assert_eq!(
        report.backends,
        encode_backends(&[(BackendKind::Claude, probe)])
    );
    assert_eq!(report.load, 0);
    assert!(report.gh_login, "the fake forge is logged in");
    assert_eq!(report.capabilities["os"], std::env::consts::OS);
    assert_eq!(report.capabilities["arch"], std::env::consts::ARCH);
    assert_eq!(h.calls(), vec![Call::Hello]);
}

#[tokio::test]
async fn hello_reports_skill_names_per_usable_backend_and_none_when_listing_fails() {
    let h = Harness::new();
    h.backend
        .scripted
        .set_skills(Ok(vec!["review".into(), "../escape".into()]));
    h.runner.hello().await.expect("hello");
    let report = h.link.reports().pop().expect("report");
    // Names only: an invalid one, such as a path, never leaves the machine.
    assert_eq!(
        report.capabilities["skills"],
        serde_json::json!({"claude": ["review"]})
    );

    h.backend
        .scripted
        .set_skills(Err(threadlane_core::backend::BackendError::Failed(
            "no home".into(),
        )));
    h.runner.hello().await.expect("hello");
    let report = h.link.reports().pop().expect("report");
    // A failed listing reports nothing for it, so it shows unknown, not missing.
    assert_eq!(report.capabilities["skills"], serde_json::json!({}));
}

#[tokio::test]
async fn an_import_is_written_for_this_space_and_reported_skill_by_skill() {
    use threadlane_core::link::HubMessage;
    use threadlane_core::model::BackendKind;
    use threadlane_core::skill_import::{
        BundleSkill, BundleSource, ProviderReadiness, SkillBundle, SkillChange, SkillFile,
        SkillReadiness, SkillResult, installed,
    };
    let mut base = None;
    let h = Harness::with_config(|config| {
        config.poll = HOUR;
        config.heartbeat = HOUR;
        base = config.imported_skills.clone();
    });
    let base = base.expect("the harness takes imports");
    h.backend
        .scripted
        .set_skills(Ok(vec!["mine".into(), "junit".into()]));
    let (shutdown, task) = h.spawn_run();
    eventually("the first claim", || h.link.count(is_request_work) == 1).await;
    assert_eq!(
        h.link.reports()[0].capabilities["skill_import"],
        serde_json::json!(true)
    );
    // An earlier import of the same content: found by the backend, unchanged.
    std::fs::create_dir_all(base.join("skills/junit")).unwrap();
    std::fs::write(base.join("skills/junit/SKILL.md"), "reviewed").unwrap();
    let skill = |name: &str| BundleSkill {
        name: name.into(),
        files: vec![SkillFile {
            path: "SKILL.md".into(),
            executable: false,
            data: b"reviewed".as_slice().into(),
        }],
    };
    h.link.push(HubMessage::ImportSkills {
        id: "one".into(),
        bundle: Box::new(SkillBundle {
            name: "testing".into(),
            source: BundleSource {
                repository: "acme/plugins".into(),
                path: String::new(),
                commit: "a".repeat(40),
                reference: None,
            },
            license: None,
            license_text: None,
            skills: vec![skill("junit"), skill("mine"), skill("fresh")],
        }),
    });
    eventually("the import's report", || !h.link.imported().is_empty()).await;
    let (id, outcome) = h.link.imported().remove(0);
    let outcome = outcome.expect("imported");
    assert_eq!(id, "one");
    assert_eq!(outcome[0].result, SkillResult::Unchanged);
    assert_eq!(outcome[0].found_by, [BackendKind::Claude]);
    // A confirmed name conflict: the backend already lists one of that name.
    let SkillResult::Kept { reason } = &outcome[1].result else {
        panic!("kept: {:?}", outcome[1].result);
    };
    assert!(reason.contains("claude skill of that name"), "{reason}");
    assert!(outcome[1].readiness.is_empty());
    assert!(!base.join("skills/mine").exists());
    assert_eq!(outcome[2].result, SkillResult::Installed);
    assert_eq!(
        outcome[0].readiness,
        [ProviderReadiness {
            backend: BackendKind::Claude,
            state: SkillReadiness::Ready,
        }]
    );
    // The scripted backend never lists it, and the report says so.
    assert!(outcome[2].found_by.is_empty());
    assert_eq!(
        outcome[2].readiness,
        [ProviderReadiness {
            backend: BackendKind::Claude,
            state: SkillReadiness::NotListed,
        }]
    );
    assert_eq!(
        std::fs::read_to_string(base.join("skills/fresh/SKILL.md")).unwrap(),
        "reviewed"
    );
    // The report sent before the answer lists what this import wrote (#907).
    let report = h
        .link
        .report_before_answer("one")
        .expect("a report before the answer");
    assert_eq!(report.capabilities["skill_change"], serde_json::json!(true));
    assert_eq!(
        report.capabilities["skill_rollout_guard"],
        serde_json::json!(true)
    );
    let listed = installed(&report.capabilities).expect("listed");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].skills, ["fresh"], "only what it wrote");

    // An update replaces exactly that import's skills.
    let mut newer = skill("fresh");
    newer.files[0].data = b"newer".as_slice().into();
    h.link.push(HubMessage::ChangeSkills {
        id: "two".into(),
        change: SkillChange::Update {
            name: "testing".into(),
            commit: "a".repeat(40),
            bundle: Box::new(SkillBundle {
                name: "testing".into(),
                source: BundleSource {
                    repository: "acme/plugins".into(),
                    path: String::new(),
                    commit: "b".repeat(40),
                    reference: None,
                },
                license: None,
                license_text: None,
                skills: vec![newer],
            }),
        },
    });
    eventually("the update's report", || h.link.imported().len() == 2).await;
    let (id, outcome) = h.link.imported().remove(1);
    assert_eq!(id, "two");
    assert_eq!(outcome.expect("updated")[0].result, SkillResult::Updated);
    assert_eq!(
        std::fs::read_to_string(base.join("skills/fresh/SKILL.md")).unwrap(),
        "newer"
    );
    assert_eq!(
        std::fs::read_to_string(base.join("skills/junit/SKILL.md")).unwrap(),
        "reviewed",
        "another import's skill is left alone"
    );
    let report = h
        .link
        .report_before_answer("two")
        .expect("a report before the answer");
    let listed = installed(&report.capabilities).expect("listed");
    assert_eq!(listed[0].source.commit, "b".repeat(40));

    // The hub originally saw no install; by dispatch there is a disjoint
    // import from the same folder. The worker, not just the hub, must refuse.
    h.link.push(HubMessage::ChangeSkills {
        id: "stale-pin".into(),
        change: SkillChange::SyncPinned {
            expected: None,
            bundle: Box::new(SkillBundle {
                name: "testing".into(),
                source: BundleSource {
                    commit: "c".repeat(40),
                    ..listed[0].source.clone()
                },
                license: None,
                license_text: None,
                skills: vec![skill("late")],
            }),
        },
    });
    eventually("the stale pin's report", || h.link.imported().len() == 3).await;
    let (_, outcome) = h.link.imported().remove(2);
    assert!(outcome.unwrap_err().contains("import changed"));
    assert!(!base.join("skills/late").exists());

    // A removal naming the replaced revision is stale and changes nothing.
    let remove = |id: &str, digit: char| HubMessage::ChangeSkills {
        id: id.into(),
        change: SkillChange::Remove {
            name: "testing".into(),
            commit: digit.to_string().repeat(40),
        },
    };
    h.link.push(remove("three", 'a'));
    eventually("the stale removal's report", || {
        h.link.imported().len() == 4
    })
    .await;
    let (_, outcome) = h.link.imported().remove(3);
    assert!(outcome.unwrap_err().contains("no longer installed"));
    assert!(base.join("skills/fresh").exists());
    h.link.push(remove("four", 'b'));
    eventually("the removal's report", || h.link.imported().len() == 5).await;
    let (_, outcome) = h.link.imported().remove(4);
    assert_eq!(outcome.expect("removed")[0].result, SkillResult::Removed);
    assert!(!base.join("skills/fresh").exists());
    assert!(base.join("skills/junit").exists());
    let report = h
        .link
        .report_before_answer("four")
        .expect("a report before the answer");
    assert_eq!(installed(&report.capabilities), Some(Vec::new()));

    shutdown.send(()).expect("runner is running");
    task.await.expect("task").expect("run");
}

#[cfg(unix)]
#[tokio::test]
async fn a_startup_recovery_that_fails_leaves_the_inventory_unknown_until_it_is_retried() {
    use std::os::unix::fs::PermissionsExt;
    use threadlane_core::link::HubMessage;
    use threadlane_core::skill_import::{
        BundleSkill, BundleSource, SkillBundle, SkillChange, SkillFile, installed,
    };
    let mut base = None;
    let first = Harness::with_config(|config| {
        config.poll = HOUR;
        config.heartbeat = HOUR;
        base = config.imported_skills.clone();
    });
    let base = base.expect("the harness takes imports");
    let (shutdown, task) = first.spawn_run();
    eventually("the first claim", || first.link.count(is_request_work) == 1).await;
    first.link.push(HubMessage::ImportSkills {
        id: "one".into(),
        bundle: Box::new(SkillBundle {
            name: "testing".into(),
            source: BundleSource {
                repository: "acme/plugins".into(),
                path: String::new(),
                commit: "a".repeat(40),
                reference: None,
            },
            license: None,
            license_text: None,
            skills: vec![BundleSkill {
                name: "fresh".into(),
                files: vec![SkillFile {
                    path: "SKILL.md".into(),
                    executable: false,
                    data: b"reviewed".as_slice().into(),
                }],
            }],
        }),
    });
    eventually("the import's report", || !first.link.imported().is_empty()).await;
    shutdown.send(()).expect("runner is running");
    task.await.expect("task").expect("run");

    // A stop left the skill aside, and its folder can't be written for now.
    std::fs::create_dir_all(base.join("replaced")).unwrap();
    std::fs::rename(base.join("skills/fresh"), base.join("replaced/fresh")).unwrap();
    let skills = base.join("skills");
    std::fs::set_permissions(&skills, std::fs::Permissions::from_mode(0o555)).unwrap();
    let again = base.clone();
    let second = Harness::with_config(move |config| {
        config.poll = HOUR;
        config.heartbeat = HOUR;
        config.imported_skills = Some(again);
    });
    let (shutdown, task) = second.spawn_run();
    eventually("the first claim", || {
        second.link.count(is_request_work) == 1
    })
    .await;
    let hello = second.link.reports()[0].clone();
    assert_eq!(
        installed(&hello.capabilities),
        None,
        "unknown, never reported without the skill set aside"
    );

    // Writable again: the next change retries the recovery first.
    std::fs::set_permissions(&skills, std::fs::Permissions::from_mode(0o755)).unwrap();
    second.link.push(HubMessage::ChangeSkills {
        id: "two".into(),
        change: SkillChange::Remove {
            name: "other".into(),
            commit: "c".repeat(40),
        },
    });
    eventually("the change's report", || !second.link.imported().is_empty()).await;
    assert!(base.join("skills/fresh/SKILL.md").exists(), "put back");
    let report = second
        .link
        .report_before_answer("two")
        .expect("a report before the answer");
    let listed = installed(&report.capabilities).expect("known again");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].skills, ["fresh"]);
    shutdown.send(()).expect("runner is running");
    task.await.expect("task").expect("run");
}

/// Imports one skill into a harness whose backend is set up by `setup`, and
/// returns what the worker reported of it.
async fn import_one(
    setup: impl FnOnce(&threadlane_testkit::ScriptedBackend),
) -> threadlane_core::skill_import::SkillOutcome {
    use threadlane_core::link::HubMessage;
    use threadlane_core::skill_import::{BundleSkill, BundleSource, SkillBundle, SkillFile};
    let h = Harness::with_config(|config| {
        config.poll = HOUR;
        config.heartbeat = HOUR;
    });
    setup(&h.backend.scripted);
    let (shutdown, task) = h.spawn_run();
    eventually("the first claim", || h.link.count(is_request_work) == 1).await;
    h.link.push(HubMessage::ImportSkills {
        id: "one".into(),
        bundle: Box::new(SkillBundle {
            name: "testing".into(),
            source: BundleSource {
                repository: "acme/plugins".into(),
                path: String::new(),
                commit: "a".repeat(40),
                reference: None,
            },
            license: None,
            license_text: None,
            skills: vec![BundleSkill {
                name: "fresh".into(),
                files: vec![SkillFile {
                    path: "SKILL.md".into(),
                    executable: false,
                    data: b"reviewed".as_slice().into(),
                }],
            }],
        }),
    });
    eventually("the import's report", || !h.link.imported().is_empty()).await;
    let (_, outcome) = h.link.imported().remove(0);
    shutdown.send(()).expect("runner is running");
    task.await.expect("task").expect("run");
    outcome.expect("imported").remove(0)
}

#[tokio::test]
async fn an_imported_skill_s_files_are_reported_apart_from_whether_a_provider_can_load_it() {
    use threadlane_core::skill_import::{ProviderReadiness, SkillReadiness, SkillResult};
    let claude = |state| {
        vec![ProviderReadiness {
            backend: BackendKind::Claude,
            state,
        }]
    };
    // Copied, but the provider cannot load imported skills.
    let unsupported = import_one(|backend| {
        backend.set_imports_unsupported(Some("did not take the folder; update it".into()));
    })
    .await;
    assert_eq!(unsupported.result, SkillResult::Installed);
    assert_eq!(
        unsupported.readiness,
        claude(SkillReadiness::Unsupported {
            reason: "did not take the folder; update it".into()
        })
    );
    // Copied, but the provider's listing failed, so it is unknown.
    let failed = import_one(|backend| {
        backend.set_skills(Err(threadlane_core::backend::BackendError::Failed(
            "the catalog was invalid".into(),
        )));
    })
    .await;
    assert_eq!(failed.result, SkillResult::Installed);
    let [
        ProviderReadiness {
            state: SkillReadiness::DiscoveryFailed { reason },
            ..
        },
    ] = failed.readiness.as_slice()
    else {
        panic!("a failed listing: {:?}", failed.readiness);
    };
    assert!(reason.contains("the catalog was invalid"), "{reason}");
}

#[tokio::test]
async fn a_nudge_triggers_a_claim() {
    let h = Harness::with_config(|config| {
        config.poll = HOUR;
        config.heartbeat = HOUR;
    });
    let (shutdown, task) = h.spawn_run();
    eventually("the first claim", || h.link.count(is_request_work) == 1).await;
    settle().await;
    assert_eq!(
        h.link.count(is_request_work),
        1,
        "no claim without a reason"
    );

    h.link.nudge();
    eventually("a claim after the nudge", || {
        h.link.count(is_request_work) == 2
    })
    .await;

    shutdown.send(()).expect("runner is running");
    task.await.expect("task").expect("run");
    assert_eq!(
        h.calls(),
        vec![Call::Hello, Call::RequestWork, Call::RequestWork]
    );
}

#[tokio::test]
async fn idle_runners_sharing_slots_do_not_wake_each_other() {
    // Two spaces of one service with nothing to do. Each one's claim takes a
    // slot, finds no work and hands the slot back; that must not wake the
    // other one to claim again, or the two spin forever (0.1.78).
    let pool = threadlane_runner::SlotPool::new(2);
    let quiet = |config: &mut threadlane_runner::RunnerConfig| {
        config.poll = HOUR;
        config.heartbeat = HOUR;
    };
    let work = Harness::with_config(quiet).sharing(&pool);
    let personal = Harness::with_config(quiet).sharing(&pool);
    let (stop_work, work_task) = work.spawn_run();
    let (stop_personal, personal_task) = personal.spawn_run();
    eventually("both first claims", || {
        work.link.count(is_request_work) >= 1 && personal.link.count(is_request_work) >= 1
    })
    .await;
    settle().await;
    assert_eq!(
        (
            work.link.count(is_request_work),
            personal.link.count(is_request_work)
        ),
        (1, 1),
        "no claim without a reason"
    );
    assert_eq!(pool.free(), 2);

    // A nudge to one still claims there, and only there.
    work.link.nudge();
    eventually("a claim after the nudge", || {
        work.link.count(is_request_work) == 2
    })
    .await;
    settle().await;
    assert_eq!(personal.link.count(is_request_work), 1);

    stop_work.send(()).expect("runner is running");
    stop_personal.send(()).expect("runner is running");
    work_task.await.expect("task").expect("run");
    personal_task.await.expect("task").expect("run");
}

#[tokio::test]
async fn the_poll_interval_triggers_a_claim_without_a_nudge() {
    let h = Harness::with_config(|config| config.heartbeat = HOUR);
    let (shutdown, task) = h.spawn_run();
    eventually("the first claim and both timers", || {
        h.link.count(is_request_work) == 1 && h.clock.sleepers() == 2
    })
    .await;

    h.clock.advance(POLL - Duration::from_secs(1));
    settle().await;
    assert_eq!(h.link.count(is_request_work), 1);

    h.clock.advance(Duration::from_secs(1));
    eventually("a claim on the poll", || {
        h.link.count(is_request_work) == 2 && h.clock.sleepers() == 2
    })
    .await;

    h.clock.advance(POLL);
    eventually("a claim on the next poll", || {
        h.link.count(is_request_work) == 3
    })
    .await;

    shutdown.send(()).expect("runner is running");
    task.await.expect("task").expect("run");
}

#[tokio::test]
async fn heartbeats_carry_the_held_leases_and_load_and_renew_them() {
    let h = Harness::with_config(|config| config.poll = HOUR);
    hanging_lanes(&h, &[LANE]);
    let held = lease(LANE);
    let renewed = Lease {
        expires_at: held.expires_at + Duration::from_secs(60),
        ..held
    };
    h.link.push_heartbeat(Ok(vec![renewed]));

    let (shutdown, task) = h.spawn_run();
    // Heartbeat, poll, and the run's wall-time limit.
    eventually("the lane is running", || {
        h.link.journal().len() == 1 && h.clock.sleepers() == 3
    })
    .await;
    assert!(heartbeats(&h).is_empty());

    h.clock.advance(HEARTBEAT);
    eventually("the first heartbeat", || {
        heartbeats(&h).len() == 1 && h.clock.sleepers() == 3
    })
    .await;
    h.clock.advance(HEARTBEAT);
    eventually("the second heartbeat", || heartbeats(&h).len() == 2).await;

    assert_eq!(
        heartbeats(&h),
        vec![
            Call::Heartbeat {
                leases: vec![held],
                load: 1,
            },
            Call::Heartbeat {
                leases: vec![renewed],
                load: 1,
            },
        ]
    );
    let probe = h.backend.scripted.probe().await.expect("probe");
    let report = h.link.reports().pop().expect("reports");
    assert_eq!(
        report.backends,
        encode_backends(&[(BackendKind::Claude, probe)])
    );

    shutdown.send(()).expect("runner is running");
    task.await.expect("task").expect("run");
    assert_eq!(
        releases(&h),
        vec![renewed],
        "released with the renewed lease"
    );
}

#[tokio::test]
async fn a_heartbeat_that_drops_a_lease_stops_that_lane() {
    let h = Harness::with_config(|config| config.poll = HOUR);
    hanging_lanes(&h, &[3, 4]);
    h.link.push_heartbeat(Ok(vec![lease(4)]));

    let (shutdown, task) = h.spawn_run();
    eventually("both lanes are running", || {
        h.backend.scripted.received().len() == 2 && h.clock.sleepers() == 4
    })
    .await;

    h.clock.advance(HEARTBEAT);
    eventually("the dropped lane stops", || h.backend.stops() == 1).await;
    settle().await;
    assert_eq!(
        heartbeats(&h),
        vec![Call::Heartbeat {
            leases: vec![lease(3), lease(4)],
            load: 2,
        }]
    );
    assert!(!h.calls().iter().any(is_fail));
    assert!(!h.calls().iter().any(is_release));

    shutdown.send(()).expect("runner is running");
    task.await.expect("task").expect("run");
    assert_eq!(h.backend.stops(), 2);
    assert_eq!(
        releases(&h),
        vec![lease(4)],
        "the lost lease is never released"
    );
    assert!(!h.calls().iter().any(is_fail));
}

#[tokio::test]
async fn a_released_lane_refills_a_slot_below_runner_capacity() {
    let h = Harness::with_config(|config| config.poll = HOUR);
    h.link.grant(lease(3));
    h.link.push_request_work(Ok(None)); // The machine's single shared slot is occupied.
    h.link.grant(lease(4));

    let (shutdown, task) = h.spawn_run();
    eventually("both lanes finish without a poll or nudge", || {
        releases(&h) == [lease(3), lease(4)]
    })
    .await;
    shutdown.send(()).expect("runner is running");
    task.await.expect("task").expect("run");
}

#[tokio::test]
async fn at_most_max_parallel_lanes_run_at_once() {
    let h = Harness::with_config(|config| config.poll = HOUR);
    hanging_lanes(&h, &[3, 4, 5]);
    h.link.push_heartbeat(Ok(vec![lease(4)]));

    let (shutdown, task) = h.spawn_run();
    eventually("two lanes are running", || {
        h.backend.scripted.received().len() == 2
    })
    .await;
    settle().await;
    assert_eq!(h.link.count(is_request_work), 2, "no claim while saturated");
    assert_eq!(h.backend.scripted.received().len(), 2);

    // Losing lane 3 frees a slot, which is filled at once.
    h.clock.advance(HEARTBEAT);
    eventually("the third lane runs", || {
        h.backend.scripted.received().len() == 3
    })
    .await;
    assert_eq!(h.backend.stops(), 1);
    assert_eq!(h.link.count(is_request_work), 3);

    shutdown.send(()).expect("runner is running");
    task.await.expect("task").expect("run");
    let mut released = releases(&h);
    released.sort_by_key(|lease| lease.lane_id);
    assert_eq!(released, vec![lease(4), lease(5)]);
}

#[tokio::test]
async fn shutdown_stops_running_backends_and_releases_their_leases() {
    let h = Harness::new();
    hanging_lanes(&h, &[3, 4]);

    let (shutdown, task) = h.spawn_run();
    eventually("both lanes are running", || {
        h.backend.scripted.received().len() == 2 && h.link.journal().len() == 2
    })
    .await;
    assert_eq!(h.backend.stops(), 0);

    shutdown.send(()).expect("runner is running");
    task.await.expect("task").expect("run");

    assert_eq!(h.backend.stops(), 2);
    let mut released = releases(&h);
    released.sort_by_key(|lease| lease.lane_id);
    assert_eq!(released, vec![lease(3), lease(4)]);
    assert!(
        !h.calls().iter().any(is_fail),
        "shutdown does not fail runs"
    );
}

#[tokio::test]
async fn a_kill_inside_a_lane_stops_the_runner() {
    let h = Harness::with_plan(CrashPlan::kill_at(runner::AFTER_CLAIM));
    h.link.grant(lease(LANE));

    let (_shutdown, task) = h.spawn_run();
    let result = task.await.expect("task");

    assert!(
        matches!(
            result,
            Err(RunnerError::Killed(Killed {
                step: runner::AFTER_CLAIM
            }))
        ),
        "{result:?}"
    );
    assert!(!h.calls().iter().any(is_release));
}
