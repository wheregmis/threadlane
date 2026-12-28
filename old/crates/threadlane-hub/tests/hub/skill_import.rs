//! Reviewing an Agent Plugins bundle from GitHub and installing it on one
//! worker (#884).

use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value as Json, json};
use threadlane_core::client::{ApiError, OrgReply, OrgRequest};
use threadlane_core::ids::MachineId;
use threadlane_core::link::{HubLink, HubMessage, LinkError};
use threadlane_core::model::{MachineReport, MachineStatus};
use threadlane_core::skill_import::{
    BundlePreview, ImportState, InstalledBundle, SkillBundle, SkillOutcome, SkillResult,
};
use threadlane_core::store::MachineStore;
use threadlane_testkit::fakes::FakeGithub;

use crate::common::{TestHub, usable_report};

const REPO: &str = "repos/acme/plugins";
const FOLDER: &str = "plugins/testing";
const SCHEMA: &str = "https://agent-plugins.org/schemas/1.0.0/plugin.schema.json";

fn commit(digit: char) -> String {
    digit.to_string().repeat(40)
}

fn base64(text: &str) -> String {
    // The same encoding the attachment type puts on the wire.
    threadlane_core::attachment::ImageAttachment::new(String::new(), text.into()).base64()
}

fn skill_md(name: &str) -> String {
    format!("---\nname: {name}\ndescription: 'About {name}'\n---\nUse {name}.\n")
}

/// Puts a bundle of `files` (path, mode, content) at `commit`, where `main`
/// now points.
fn publish(github: &FakeGithub, commit: &str, files: &[(&str, &str, &str)]) {
    github.set_read(&format!("{REPO}/commits/main"), json!({ "sha": commit }));
    let mut tree: Vec<Json> = Vec::new();
    for (index, (path, mode, text)) in files.iter().enumerate() {
        let sha = format!("{}-{index}", &commit[..4]);
        tree.push(
            json!({"path": path, "mode": mode, "type": "blob", "sha": sha, "size": text.len()}),
        );
        github.set_read(
            &format!("{REPO}/git/blobs/{sha}"),
            json!({"encoding": "base64", "content": base64(text)}),
        );
    }
    github.set_read(
        &format!("{REPO}/git/trees/{commit}:{FOLDER}?recursive=1"),
        json!({"truncated": false, "tree": tree}),
    );
    github.set_read(
        &format!("{REPO}/license?ref={commit}"),
        json!({"license": {"spdx_id": "Apache-2.0"}, "encoding": "base64", "content": base64("License text")}),
    );
}

fn manifest() -> String {
    json!({"$schema": SCHEMA, "name": "testing", "version": "1.2.0", "license": "MIT",
        "extensions": {"com.example.client": {}}})
    .to_string()
}

async fn hub() -> (TestHub, FakeGithub) {
    let github = FakeGithub::default();
    let hub = TestHub::start().await;
    let core = hub.core.clone().with_github(Arc::new(github.clone()));
    (TestHub::around(core, hub.clock.clone()).await, github)
}

fn importing() -> MachineReport {
    let mut report = usable_report();
    report.capabilities = json!({"skill_import": true});
    report
}

async fn preview(hub: &TestHub) -> Result<BundlePreview, ApiError> {
    let source = format!("https://github.com/acme/plugins/tree/main/{FOLDER}");
    match hub
        .api
        .org(OrgRequest::PreviewSkillBundle { source })
        .await?
    {
        OrgReply::SkillBundle { preview } => Ok(preview),
        other => panic!("{other:?}"),
    }
}

async fn install(
    hub: &TestHub,
    review: &str,
    machine: MachineId,
) -> Result<Vec<SkillOutcome>, ApiError> {
    let request = OrgRequest::InstallSkillBundle {
        review: review.to_owned(),
        machine,
    };
    match hub.api.org(request).await? {
        OrgReply::SkillsImported { skills } => Ok(skills),
        other => panic!("{other:?}"),
    }
}

/// The next import `link` is sent, if any comes soon.
async fn received(link: &Arc<dyn HubLink>) -> Option<(String, SkillBundle)> {
    let next = async {
        loop {
            if let HubMessage::ImportSkills { id, bundle } = link.next_message().await? {
                return Some((id, *bundle));
            }
        }
    };
    tokio::time::timeout(Duration::from_millis(300), next)
        .await
        .ok()
        .flatten()
}

#[tokio::test]
async fn a_preview_shows_the_commit_license_skills_and_what_is_left_out() {
    let (hub, github) = hub().await;
    hub.link.hello(&importing()).await.unwrap();
    let (older, _older_link) = hub.other_machine("older").await;
    let (junit, linked) = (skill_md("junit"), skill_md("linked"));
    publish(
        &github,
        &commit('a'),
        &[
            ("plugin.json", "100644", &manifest()),
            ("README.md", "100644", "# Testing"),
            ("mcp.json", "100644", "{}"),
            ("hooks", "040000", ""),
            ("com.example.client", "040000", ""),
            ("skills/junit/SKILL.md", "100644", &junit),
            ("skills/junit/bin/run.sh", "100755", "#!/bin/sh\n"),
            ("skills/linked/SKILL.md", "100644", &linked),
            ("skills/linked/passwd", "120000", "/etc/passwd"),
            ("skills/unnamed/SKILL.md", "100644", "No frontmatter"),
        ],
    );
    let shown = preview(&hub).await.unwrap();
    assert_eq!(shown.source.repository, "acme/plugins");
    assert_eq!(shown.source.path, FOLDER);
    assert_eq!(shown.source.commit, commit('a'));
    assert_eq!(
        shown.source.reference.as_deref(),
        Some("main"),
        "an update follows it"
    );
    assert_eq!(shown.version.as_deref(), Some("1.2.0"));
    assert_eq!(shown.license.as_deref(), Some("MIT"));
    assert_eq!(shown.repository_license.as_deref(), Some("Apache-2.0"));
    assert_eq!(shown.skills.len(), 1, "{:?}", shown.skills);
    assert_eq!(shown.skills[0].name, "junit");
    assert_eq!(shown.skills[0].description, "About junit");
    assert!(shown.skills[0].files.iter().any(|file| file.executable));
    let left: Vec<&str> = shown.left_out.iter().map(|l| l.item.as_str()).collect();
    for item in [
        "extensions.com.example.client",
        "mcp.json",
        "hooks",
        "com.example.client",
        "skills/linked",
        "skills/unnamed",
    ] {
        assert!(left.contains(&item), "{item} in {left:?}");
    }
    assert!(!left.contains(&"README.md"), "{left:?}");
    let state = |id| {
        shown
            .workers
            .iter()
            .find(|w| w.machine == id)
            .unwrap()
            .state
    };
    assert_eq!(state(hub.machine), ImportState::Ready);
    assert_eq!(state(older), ImportState::Outdated);
    assert!(
        received(&hub.link).await.is_none(),
        "a preview installs nothing"
    );
}

#[tokio::test]
async fn the_reviewed_revision_goes_to_the_selected_worker_only() {
    let (hub, github) = hub().await;
    hub.link.hello(&importing()).await.unwrap();
    let (laptop, laptop_link) = hub.other_machine("laptop").await;
    laptop_link.hello(&importing()).await.unwrap();
    let junit = skill_md("junit");
    let files = |text: &'static str| {
        [
            ("plugin.json", "100644", manifest()),
            ("skills/junit/SKILL.md", "100644", junit.clone()),
            ("skills/junit/notes.md", "100644", text.to_owned()),
        ]
    };
    let at = |commit: &str, text| {
        let files = files(text);
        let files: Vec<_> = files.iter().map(|(p, m, t)| (*p, *m, t.as_str())).collect();
        publish(&github, commit, &files);
    };
    at(&commit('a'), "reviewed");
    let reviewed = preview(&hub).await.unwrap();
    // The branch moves on between the review and the install.
    at(&commit('b'), "newer");

    let worker = async {
        let (id, bundle) = received(&laptop_link).await.expect("the selected worker");
        let outcome = vec![SkillOutcome {
            name: "junit".into(),
            result: SkillResult::Installed,
            found_by: Vec::new(),
            readiness: Vec::new(),
        }];
        // Another worker cannot answer for it.
        assert!(matches!(
            hub.link.skills_imported(&id, &Ok(Vec::new())).await,
            Err(LinkError::Rejected(_))
        ));
        laptop_link
            .skills_imported(&id, &Ok(outcome))
            .await
            .unwrap();
        bundle
    };
    let (installed, bundle) = tokio::join!(install(&hub, &reviewed.review, laptop), worker);
    assert_eq!(installed.unwrap()[0].result, SkillResult::Installed);
    assert_eq!(bundle.source.commit, commit('a'));
    assert_eq!(bundle.license_text.as_deref(), Some("License text"));
    let notes = &bundle.skills[0].files[1];
    assert_eq!(
        (notes.path.as_str(), &*notes.data),
        ("notes.md", &b"reviewed"[..])
    );
    assert!(received(&hub.link).await.is_none(), "not selected");

    let newer = preview(&hub).await.unwrap();
    assert_ne!(newer.review, reviewed.review);
}

#[tokio::test]
async fn an_install_needs_a_review_kept_by_this_space_and_a_ready_worker() {
    let (hub, github) = hub().await;
    let junit = skill_md("junit");
    publish(
        &github,
        &commit('a'),
        &[
            ("plugin.json", "100644", &manifest()),
            ("skills/junit/SKILL.md", "100644", &junit),
        ],
    );
    let review = preview(&hub).await.unwrap().review;
    hub.hello().await;
    let refused = install(&hub, &review, hub.machine).await.unwrap_err();
    assert!(refused.to_string().contains("older version"), "{refused}");
    hub.link.hello(&importing()).await.unwrap();
    hub.db
        .set_machine_status(hub.machine, MachineStatus::Offline)
        .await
        .unwrap();
    let refused = install(&hub, &review, hub.machine).await.unwrap_err();
    assert!(refused.to_string().contains("offline"), "{refused}");

    // Another space has not reviewed it.
    let other = TestHub::start().await;
    other.link.hello(&importing()).await.unwrap();
    assert!(matches!(
        install(&other, &review, other.machine).await,
        Err(ApiError::NotFound(_))
    ));
    assert!(received(&other.link).await.is_none());
}

#[tokio::test]
async fn an_unsafe_or_unreadable_bundle_is_refused() {
    let (hub, github) = hub().await;
    let junit = skill_md("junit");
    for path in [
        "skills/junit/../../evil",
        "skills/../evil",
        "skills/junit/a\\b",
    ] {
        publish(
            &github,
            &commit('a'),
            &[
                ("plugin.json", "100644", &manifest()),
                ("skills/junit/SKILL.md", "100644", &junit),
                (path, "100644", "x"),
            ],
        );
        let refused = preview(&hub).await.unwrap_err();
        assert!(refused.to_string().contains("unsafe path"), "{refused}");
    }
    // A linked skills folder is not followed.
    publish(
        &github,
        &commit('a'),
        &[
            ("plugin.json", "100644", &manifest()),
            ("skills", "120000", "../other"),
        ],
    );
    let refused = preview(&hub).await.unwrap_err();
    assert!(refused.to_string().contains("no skill"), "{refused}");
    publish(&github, &commit('a'), &[("README.md", "100644", "x")]);
    let refused = preview(&hub).await.unwrap_err();
    assert!(refused.to_string().contains("plugin.json"), "{refused}");
}

// Updating and removing imported skills (#907).

/// A worker that can change its imports and lists `bundles` as imported.
fn changing(bundles: &[(&str, char, &[&str])]) -> MachineReport {
    let mut report = usable_report();
    let bundles: Vec<Json> = bundles
        .iter()
        .map(|(name, digit, skills)| {
            json!({"name": name, "skills": skills, "source": {
                "repository": "acme/plugins", "path": FOLDER,
                "commit": commit(*digit), "reference": "main"}})
        })
        .collect();
    report.capabilities = json!({"skill_import": true, "skill_change": true, "skill_rollout_guard": true,
        "imported_skills": bundles});
    report
}

async fn org(hub: &TestHub, request: OrgRequest) -> Result<OrgReply, ApiError> {
    hub.api.org(request).await
}

async fn imported(hub: &TestHub) -> threadlane_core::skill_import::ImportedSkills {
    match org(hub, OrgRequest::ImportedSkills).await.unwrap() {
        OrgReply::ImportedSkills { imported } => imported,
        other => panic!("{other:?}"),
    }
}

async fn preview_update(
    hub: &TestHub,
    machine: MachineId,
    at: char,
) -> Result<threadlane_core::skill_import::SkillUpdate, ApiError> {
    let request = OrgRequest::PreviewSkillUpdate {
        machine,
        name: "testing".into(),
        commit: commit(at),
    };
    match org(hub, request).await? {
        OrgReply::SkillUpdate { update } => Ok(*update),
        other => panic!("{other:?}"),
    }
}

async fn changed(hub: &TestHub, request: OrgRequest) -> Result<Vec<SkillOutcome>, ApiError> {
    match org(hub, request).await? {
        OrgReply::SkillsImported { skills } => Ok(skills),
        other => panic!("{other:?}"),
    }
}

fn update_request(review: &str, machine: MachineId, at: char) -> OrgRequest {
    OrgRequest::UpdateSkillBundle {
        review: review.to_owned(),
        machine,
        name: "testing".into(),
        commit: commit(at),
    }
}

fn remove_request(machine: MachineId, at: char) -> OrgRequest {
    OrgRequest::RemoveSkillBundle {
        machine,
        name: "testing".into(),
        commit: commit(at),
    }
}

/// The next change `link` is sent, if any comes soon.
async fn change_received(
    link: &Arc<dyn HubLink>,
) -> Option<(String, threadlane_core::skill_import::SkillChange)> {
    let next = async {
        loop {
            if let HubMessage::ChangeSkills { id, change } = link.next_message().await? {
                return Some((id, change));
            }
        }
    };
    tokio::time::timeout(Duration::from_millis(300), next)
        .await
        .ok()
        .flatten()
}

fn outcome(name: &str, result: SkillResult) -> SkillOutcome {
    SkillOutcome {
        name: name.into(),
        result,
        found_by: Vec::new(),
        readiness: Vec::new(),
    }
}

fn publish_junit(github: &FakeGithub, at: char, notes: &str) {
    let junit = skill_md("junit");
    publish(
        github,
        &commit(at),
        &[
            ("plugin.json", "100644", &manifest()),
            ("skills/junit/SKILL.md", "100644", &junit),
            ("skills/junit/notes.md", "100644", notes),
        ],
    );
}

#[tokio::test]
async fn an_update_shows_both_commits_and_sends_the_reviewed_one_to_that_worker_only() {
    use threadlane_core::model::{BackendKind, NewAgent, SkillBinding};
    use threadlane_core::skill_import::SkillChange;
    use threadlane_core::store::OrgStore as _;

    let (hub, github) = hub().await;
    hub.link
        .hello(&changing(&[("testing", 'a', &["junit", "pytest"])]))
        .await
        .unwrap();
    let (laptop, laptop_link) = hub.other_machine("laptop").await;
    laptop_link
        .hello(&changing(&[("testing", 'a', &["junit", "pytest"])]))
        .await
        .unwrap();
    let (_older, _older_link) = hub.other_machine("older").await;
    hub.db
        .create_agent(&NewAgent {
            skills: vec![SkillBinding {
                backend: BackendKind::Codex,
                name: "pytest".into(),
            }],
            ..NewAgent::named("Tester", "Tests")
        })
        .await
        .unwrap();

    let listed = imported(&hub).await;
    let on = |id| listed.workers.iter().find(|w| w.machine == id).unwrap();
    assert_eq!(on(laptop).state, ImportState::Ready);
    assert_eq!(on(laptop).bundles[0].source.commit, commit('a'));
    assert_eq!(on(_older).state, ImportState::Outdated);
    assert!(on(_older).bundles.is_empty());
    let bound =
        threadlane_core::skill_import::bound_to(&listed.bound, &on(laptop).bundles[0].skills);
    assert_eq!(bound, [("Tester", vec!["pytest"])]);

    publish_junit(&github, 'b', "reviewed");
    let update = preview_update(&hub, laptop, 'a').await.unwrap();
    assert_eq!(update.installed.source.commit, commit('a'));
    assert_eq!(update.preview.source.commit, commit('b'));
    assert_eq!(update.preview.source.reference.as_deref(), Some("main"));
    assert_eq!(update.worker, "laptop");
    assert!(!update.is_current());
    assert_eq!(update.dropped(), ["pytest"], "dropped skills are shown");
    assert_eq!(update.bound.len(), 1);
    assert!(
        change_received(&laptop_link).await.is_none(),
        "a review changes nothing"
    );

    // The branch moves on between the review and the update.
    publish_junit(&github, 'c', "newer");
    let worker = async {
        let (id, change) = change_received(&laptop_link)
            .await
            .expect("the selected worker");
        assert!(
            hub.link
                .skills_imported(&id, &Ok(Vec::new()))
                .await
                .is_err(),
            "another worker cannot answer for it"
        );
        let answer = vec![
            outcome("junit", SkillResult::Updated),
            outcome("pytest", SkillResult::Removed),
        ];
        laptop_link.skills_imported(&id, &Ok(answer)).await.unwrap();
        change
    };
    let (result, change) = tokio::join!(
        changed(&hub, update_request(&update.preview.review, laptop, 'a')),
        worker
    );
    assert_eq!(result.unwrap()[1].result, SkillResult::Removed);
    let SkillChange::Update {
        name,
        commit: from,
        bundle,
    } = change
    else {
        panic!("{change:?}")
    };
    assert_eq!((name.as_str(), from), ("testing", commit('a')));
    assert_eq!(
        bundle.source.commit,
        commit('b'),
        "exactly the reviewed revision"
    );
    assert_eq!(&*bundle.skills[0].files[1].data, b"reviewed");
    assert!(change_received(&hub.link).await.is_none(), "not selected");

    // Removal goes to that worker alone too.
    let worker = async {
        let (id, change) = change_received(&laptop_link)
            .await
            .expect("the selected worker");
        laptop_link
            .skills_imported(&id, &Ok(vec![outcome("junit", SkillResult::Removed)]))
            .await
            .unwrap();
        change
    };
    let (result, change) = tokio::join!(changed(&hub, remove_request(laptop, 'a')), worker);
    assert_eq!(result.unwrap()[0].result, SkillResult::Removed);
    assert_eq!(
        change,
        SkillChange::Remove {
            name: "testing".into(),
            commit: commit('a')
        }
    );
    assert!(change_received(&hub.link).await.is_none(), "not selected");
}

#[tokio::test]
async fn stale_offline_and_refused_changes_fail_clearly() {
    let (hub, github) = hub().await;
    hub.link
        .hello(&changing(&[("testing", 'a', &["junit"])]))
        .await
        .unwrap();
    let me = hub.machine;
    publish_junit(&github, 'b', "newer");
    let review = preview_update(&hub, me, 'a').await.unwrap().preview.review;

    // An import the worker no longer reports.
    let stale = changed(&hub, remove_request(me, 'z')).await.unwrap_err();
    assert!(
        matches!(&stale, ApiError::NotFound(why) if why.contains("no longer installed")),
        "{stale}"
    );
    let odd = OrgRequest::RemoveSkillBundle {
        machine: me,
        name: "testing".into(),
        commit: "é".repeat(20),
    };
    let stale = changed(&hub, odd).await.unwrap_err();
    assert!(stale.to_string().contains("éééééééééééé is no"), "{stale}");
    let stale = preview_update(&hub, me, 'z').await.unwrap_err();
    assert!(stale.to_string().contains("no longer installed"), "{stale}");
    // A review this hub does not keep.
    let unknown = changed(&hub, update_request("not-a-review", me, 'a'))
        .await
        .unwrap_err();
    assert!(
        unknown.to_string().contains("review the update again"),
        "{unknown}"
    );
    // A review of another folder.
    let elsewhere = preview(&hub).await;
    assert!(elsewhere.is_ok());
    let mut other = changing(&[("testing", 'a', &["junit"])]);
    other.capabilities["imported_skills"][0]["source"]["path"] = json!("plugins/other");
    hub.link.hello(&other).await.unwrap();
    let wrong = changed(&hub, update_request(&review, me, 'a'))
        .await
        .unwrap_err();
    assert!(wrong.to_string().contains("not of the folder"), "{wrong}");
    hub.link
        .hello(&changing(&[("testing", 'a', &["junit"])]))
        .await
        .unwrap();

    // The worker refuses, for example because its revision changed since.
    let worker = async {
        let (id, _) = change_received(&hub.link).await.expect("sent");
        hub.link
            .skills_imported(&id, &Err("no longer installed".into()))
            .await
            .unwrap();
    };
    let (refused, ()) = tokio::join!(changed(&hub, update_request(&review, me, 'a')), worker);
    let refused = refused.unwrap_err();
    assert!(
        refused.to_string().contains("refused: no longer installed"),
        "{refused}"
    );

    // A branch GitHub no longer has.
    let mut gone = changing(&[("testing", 'a', &["junit"])]);
    gone.capabilities["imported_skills"][0]["source"]["reference"] = json!("gone");
    hub.link.hello(&gone).await.unwrap();
    let unreadable = preview_update(&hub, me, 'a').await.unwrap_err();
    assert!(unreadable.to_string().contains("\"gone\""), "{unreadable}");

    // A worker that could not read its inventory: not the same as removed.
    let mut unread = changing(&[("testing", 'a', &["junit"])]);
    unread
        .capabilities
        .as_object_mut()
        .unwrap()
        .remove("imported_skills");
    hub.link.hello(&unread).await.unwrap();
    let unread = changed(&hub, remove_request(me, 'a')).await.unwrap_err();
    assert!(
        unread.to_string().contains("could not read which skills"),
        "{unread}"
    );

    // An older worker, and an offline one.
    hub.link.hello(&importing()).await.unwrap();
    let older = changed(&hub, remove_request(me, 'a')).await.unwrap_err();
    assert!(older.to_string().contains("older version"), "{older}");
    hub.link
        .hello(&changing(&[("testing", 'a', &["junit"])]))
        .await
        .unwrap();
    hub.db
        .set_machine_status(me, MachineStatus::Offline)
        .await
        .unwrap();
    for request in [update_request(&review, me, 'a'), remove_request(me, 'a')] {
        let offline = changed(&hub, request).await.unwrap_err();
        assert!(offline.to_string().contains("offline"), "{offline}");
    }
    let offline = preview_update(&hub, me, 'a').await.unwrap_err();
    assert!(offline.to_string().contains("offline"), "{offline}");
    assert!(change_received(&hub.link).await.is_none());
    // The list still shows what it last reported.
    let listed = imported(&hub).await;
    let mine = listed.workers.iter().find(|w| w.machine == me).unwrap();
    assert_eq!(mine.state, ImportState::Offline);
    assert_eq!(mine.bundles.len(), 1);

    // Another space lists none of it.
    let other = TestHub::start().await;
    assert!(
        imported(&other)
            .await
            .workers
            .iter()
            .all(|w| w.bundles.is_empty())
    );
}

fn pin_request(review: &str, expected: Option<&str>) -> OrgRequest {
    OrgRequest::PinSkillBundle {
        review: review.to_owned(),
        expected: expected.map(str::to_owned),
    }
}

fn sync_request(review: &str, machine: MachineId) -> OrgRequest {
    sync_from(review, machine, None)
}

fn sync_from(review: &str, machine: MachineId, expected: Option<InstalledBundle>) -> OrgRequest {
    OrgRequest::SyncReviewedSkillBundle {
        review: review.to_owned(),
        machine,
        expected,
    }
}

async fn assert_no_skill_write(link: &Arc<dyn HubLink>) {
    let next = async {
        while let Some(message) = link.next_message().await {
            assert!(
                !matches!(
                    message,
                    HubMessage::ImportSkills { .. } | HubMessage::ChangeSkills { .. }
                ),
                "unexpected dispatch: {message:?}"
            );
        }
    };
    let _ = tokio::time::timeout(Duration::from_millis(300), next).await;
}

#[tokio::test]
async fn a_space_pin_survives_restart_and_syncs_only_the_selected_worker() {
    use threadlane_core::model::BackendKind;
    use threadlane_core::runtime::NoHooks;
    use threadlane_core::skill_import::{RolloutState, SkillChange};

    let (hub, github) = hub().await;
    publish_junit(&github, 'b', "reviewed bytes");
    let reviewed = preview(&hub).await.unwrap();
    assert!(matches!(
        org(&hub, pin_request(&reviewed.review, None))
            .await
            .unwrap(),
        OrgReply::SkillPinChanged
    ));
    assert!(
        received(&hub.link).await.is_none(),
        "pinning never installs"
    );

    publish_junit(&github, 'c', "new branch head");
    let newer = preview(&hub).await.unwrap();
    assert!(org(&hub, pin_request(&newer.review, None)).await.is_err());

    // No GitHub reader or in-memory preview cache on the restarted hub.
    let hub = hub.restart(Arc::new(NoHooks)).await;
    hub.link.hello(&changing(&[])).await.unwrap();
    let (laptop, laptop_link) = hub.other_machine("laptop").await;
    laptop_link
        .hello(&changing(&[("testing", 'a', &["junit"])]))
        .await
        .unwrap();
    let (old, _old_link) = hub.other_machine("old").await;
    let rollout = imported(&hub).await.rollouts.pop().unwrap();
    assert_eq!(rollout.pin.review, reviewed.review);
    let status = |id| {
        rollout
            .workers
            .iter()
            .find(|row| row.machine == id)
            .unwrap()
    };
    assert_eq!(status(hub.machine).state, RolloutState::Missing);
    assert_eq!(
        status(laptop).state,
        RolloutState::Behind {
            commit: commit('a')
        }
    );
    assert_eq!(status(old).state, RolloutState::Outdated);
    assert!(
        changed(&hub, sync_request(&reviewed.review, old))
            .await
            .is_err()
    );

    let receiver = async {
        let (id, change) = change_received(&laptop_link).await.unwrap();
        let SkillChange::SyncPinned {
            expected: Some(old),
            bundle,
        } = change
        else {
            panic!("expected a guarded update");
        };
        assert!(old.is("testing", &commit('a')));
        assert_eq!(bundle.source.commit, commit('b'));
        assert_eq!(
            &*bundle.skills[0]
                .files
                .iter()
                .find(|file| file.path == "notes.md")
                .unwrap()
                .data,
            b"reviewed bytes"
        );
        let mut report = changing(&[("testing", 'b', &["junit"])]);
        report.capabilities["skills"] = json!({"codex": ["junit"]});
        laptop_link.hello(&report).await.unwrap();
        laptop_link
            .skills_imported(&id, &Ok(vec![outcome("junit", SkillResult::Updated)]))
            .await
            .unwrap();
    };
    let (result, ()) = tokio::join!(
        changed(
            &hub,
            sync_from(&reviewed.review, laptop, status(laptop).expected.clone())
        ),
        receiver
    );
    assert_eq!(result.unwrap()[0].result, SkillResult::Updated);
    assert!(
        received(&hub.link).await.is_none(),
        "another worker was not contacted"
    );

    let rollout = imported(&hub).await.rollouts.pop().unwrap();
    let row = rollout
        .workers
        .iter()
        .find(|row| row.machine == laptop)
        .unwrap();
    assert_eq!(row.state, RolloutState::Current);
    assert_eq!(row.listed_by, vec![BackendKind::Codex]);
    assert!(
        changed(
            &hub,
            sync_from(&reviewed.review, laptop, row.expected.clone())
        )
        .await
        .unwrap()
        .is_empty()
    );

    let install_on_empty_worker = async {
        let (id, change) = change_received(&hub.link).await.unwrap();
        let SkillChange::SyncPinned {
            expected: None,
            bundle,
        } = change
        else {
            panic!("expected a guarded first install");
        };
        assert_eq!(bundle.source.commit, commit('b'));
        hub.link
            .skills_imported(&id, &Ok(vec![outcome("junit", SkillResult::Installed)]))
            .await
            .unwrap();
    };
    let (result, ()) = tokio::join!(
        changed(&hub, sync_request(&reviewed.review, hub.machine)),
        install_on_empty_worker,
    );
    assert_eq!(result.unwrap()[0].result, SkillResult::Installed);

    let other_space = TestHub::start().await;
    assert!(imported(&other_space).await.rollouts.is_empty());
    assert!(
        changed(
            &other_space,
            sync_request(&reviewed.review, other_space.machine)
        )
        .await
        .is_err()
    );
    assert!(matches!(
        org(
            &hub,
            OrgRequest::UnpinSkillBundle {
                review: reviewed.review.clone()
            }
        )
        .await
        .unwrap(),
        OrgReply::SkillPinChanged
    ));
    let listing = imported(&hub).await;
    assert!(listing.rollouts.is_empty());
    assert!(
        listing
            .workers
            .iter()
            .find(|row| row.machine == laptop)
            .unwrap()
            .bundles[0]
            .is("testing", &commit('b'))
    );
    assert!(
        changed(&hub, sync_request(&reviewed.review, laptop))
            .await
            .is_err()
    );
}

#[tokio::test]
async fn replacing_a_pin_rejects_stale_actions_and_never_overwrites_an_ambiguous_import() {
    use threadlane_core::skill_import::RolloutState;
    let (hub, github) = hub().await;
    publish_junit(&github, 'a', "first");
    let first = preview(&hub).await.unwrap();
    org(&hub, pin_request(&first.review, None)).await.unwrap();
    publish_junit(&github, 'b', "second");
    let second = preview(&hub).await.unwrap();
    org(&hub, pin_request(&second.review, Some(&first.review)))
        .await
        .unwrap();
    assert!(
        org(
            &hub,
            OrgRequest::UnpinSkillBundle {
                review: first.review.clone()
            }
        )
        .await
        .is_err()
    );
    assert!(
        changed(&hub, sync_request(&first.review, hub.machine))
            .await
            .is_err()
    );

    hub.link
        .hello(&changing(&[
            ("testing", 'a', &["other"]),
            ("testing", 'c', &["junit"]),
        ]))
        .await
        .unwrap();
    let listed = imported(&hub).await;
    assert_eq!(
        listed.rollouts[0].workers[0].state,
        RolloutState::Conflicting
    );
    let (result, ()) = tokio::join!(
        changed(&hub, sync_request(&second.review, hub.machine)),
        assert_no_skill_write(&hub.link),
    );
    assert!(
        matches!(result, Err(ApiError::Invalid(message)) if message.contains("ambiguous or conflicting imports"))
    );
}

#[tokio::test]
async fn a_click_with_stale_worker_inventory_cannot_remove_unreviewed_skills() {
    let (hub, github) = hub().await;
    publish_junit(&github, 'b', "target");
    let pin = preview(&hub).await.unwrap();
    org(&hub, pin_request(&pin.review, None)).await.unwrap();
    hub.link
        .hello(&changing(&[("testing", 'a', &["junit"])]))
        .await
        .unwrap();
    let rendered = imported(&hub).await.rollouts[0].workers[0].expected.clone();
    assert!(rendered.is_some());
    hub.link
        .hello(&changing(&[("testing", 'c', &["junit", "pytest"])]))
        .await
        .unwrap();
    let (result, ()) = tokio::join!(
        changed(&hub, sync_from(&pin.review, hub.machine, rendered)),
        assert_no_skill_write(&hub.link),
    );
    assert!(
        matches!(result, Err(ApiError::Invalid(message)) if message.contains("imported skills changed"))
    );
}

#[tokio::test]
async fn changing_a_pin_while_a_worker_is_busy_keeps_the_actual_installed_revision_visible() {
    use threadlane_core::skill_import::{RolloutState, SkillChange};
    let (hub, github) = hub().await;
    hub.link.hello(&changing(&[])).await.unwrap();
    publish_junit(&github, 'a', "first");
    let first = preview(&hub).await.unwrap();
    org(&hub, pin_request(&first.review, None)).await.unwrap();
    publish_junit(&github, 'b', "second");
    let second = preview(&hub).await.unwrap();

    let receiver = async {
        let (id, change) = change_received(&hub.link).await.unwrap();
        let SkillChange::SyncPinned {
            expected: None,
            bundle,
        } = change
        else {
            panic!("expected the first pin");
        };
        assert_eq!(bundle.source.commit, commit('a'));
        tokio::time::timeout(
            Duration::from_secs(2),
            org(&hub, pin_request(&second.review, Some(&first.review))),
        )
        .await
        .expect("changing a pin must not wait for worker acknowledgement")
        .unwrap();
        hub.link
            .hello(&changing(&[("testing", 'a', &["junit"])]))
            .await
            .unwrap();
        hub.link
            .skills_imported(&id, &Ok(vec![outcome("junit", SkillResult::Installed)]))
            .await
            .unwrap();
    };
    let (result, ()) = tokio::join!(
        changed(&hub, sync_request(&first.review, hub.machine)),
        receiver
    );
    result.unwrap();
    let listing = imported(&hub).await;
    assert_eq!(listing.rollouts[0].pin.source.commit, commit('b'));
    assert_eq!(
        listing.rollouts[0].workers[0].state,
        RolloutState::Behind {
            commit: commit('a')
        }
    );
    assert!(
        changed(&hub, sync_request(&first.review, hub.machine))
            .await
            .is_err()
    );
    assert_no_skill_write(&hub.link).await;
}

#[tokio::test]
async fn cancelled_sync_does_not_leave_a_pending_worker_request() {
    let (hub, github) = hub().await;
    hub.link.hello(&changing(&[])).await.unwrap();
    publish_junit(&github, 'b', "target");
    let pin = preview(&hub).await.unwrap();
    org(&hub, pin_request(&pin.review, None)).await.unwrap();
    let api = hub.api.clone();
    let request = sync_request(&pin.review, hub.machine);
    let pending = tokio::spawn(async move { api.org(request).await });
    let (id, _) = change_received(&hub.link).await.unwrap();
    pending.abort();
    assert!(pending.await.unwrap_err().is_cancelled());
    assert!(matches!(
        hub.link.skills_imported(&id, &Ok(Vec::new())).await,
        Err(LinkError::Rejected(_))
    ));
}
