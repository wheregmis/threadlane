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
    BundlePreview, ImportState, SkillBundle, SkillOutcome, SkillResult,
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
