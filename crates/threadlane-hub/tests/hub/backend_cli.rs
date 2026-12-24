//! The backend CLIs' versions and the updates the owner asks for (T-0890).

use std::sync::Arc;
use std::time::Duration;

use threadlane_core::backend::{BackendError, Probe};
use threadlane_core::cli_update::{CliUpdate, CliVersion};
use threadlane_core::client::{ApiError, OrgReply, OrgRequest};
use threadlane_core::model::BackendKind;
use threadlane_testkit::ScriptedBackend;

use crate::common::TestHub;

fn probe(version: Option<&str>) -> Probe {
    Probe {
        installed: version.is_some(),
        version: version.map(str::to_owned),
        logged_in: true,
        account_label: None,
        usage: Vec::new(),
    }
}

async fn versions(hub: &TestHub) -> Vec<CliVersion> {
    let reply = tokio::time::timeout(
        Duration::from_secs(10),
        hub.api.org(OrgRequest::BackendCliVersions),
    )
    .await
    .expect("the version check answers")
    .unwrap();
    let OrgReply::BackendCliVersions { versions } = reply else {
        panic!("{reply:?}")
    };
    versions
}

/// Each backend is listed with what it reports; a registry that cannot be
/// reached or a missing CLI leaves the unknown version empty, never an error.
#[tokio::test]
async fn versions_are_listed_per_backend_and_failures_leave_them_unknown() {
    let hub = TestHub::start().await;
    let clock = Arc::new(hub.clock.clone());
    let claude = ScriptedBackend::new(BackendKind::Claude, clock.clone());
    claude.set_probe(probe(Some("2.1.325")));
    claude.set_cli_latest(Ok(Some("2.1.357".into())));
    claude.set_cli_update(Ok("2.1.357".into()), None);
    let codex = ScriptedBackend::new(BackendKind::Codex, clock.clone());
    codex.set_probe(probe(Some("0.166.0")));
    codex.set_cli_latest(Err(BackendError::Failed("npm registry: offline".into())));
    codex.set_cli_update(Ok("0.180.0".into()), None);
    let opencode = ScriptedBackend::new(BackendKind::Opencode, clock);
    opencode.set_probe(probe(None));
    let hub = TestHub::around(
        hub.core
            .with_backends(vec![Arc::new(claude), Arc::new(codex), Arc::new(opencode)]),
        hub.clock,
    )
    .await;

    let versions = versions(&hub).await;
    assert_eq!(
        versions,
        [
            CliVersion {
                backend: BackendKind::Claude,
                installed: Some("2.1.325".into()),
                latest: Some("2.1.357".into()),
                updatable: true,
                update: None,
            },
            CliVersion {
                backend: BackendKind::Codex,
                installed: Some("0.166.0".into()),
                latest: None,
                updatable: true,
                update: None,
            },
            CliVersion {
                backend: BackendKind::Opencode,
                installed: None,
                latest: None,
                updatable: false,
                update: None,
            },
        ]
    );
    let offered = versions
        .iter()
        .filter(|version| version.update_available())
        .map(|version| version.backend)
        .collect::<Vec<_>>();
    assert_eq!(offered, [BackendKind::Claude]);
}

/// An update runs only when asked, in the background: the request answers
/// while it runs, asking again does not start a second one, and the next
/// check reports the version the CLI has afterwards.
#[tokio::test]
async fn an_update_runs_only_when_asked_and_reports_how_it_went() {
    let hub = TestHub::start().await;
    let clock = Arc::new(hub.clock.clone());
    let claude = Arc::new(ScriptedBackend::new(BackendKind::Claude, clock));
    claude.set_probe(probe(Some("2.1.325")));
    claude.set_cli_latest(Ok(Some("2.1.357".into())));
    let gate = Arc::new(tokio::sync::Notify::new());
    claude.set_cli_update(Ok("2.1.357".into()), Some(Arc::clone(&gate)));
    let hub = TestHub::around(hub.core.with_backends(vec![claude.clone()]), hub.clock).await;

    // Checking never updates.
    versions(&hub).await;
    assert_eq!(claude.cli_updates(), 0);

    let update = OrgRequest::UpdateBackendCli {
        backend: BackendKind::Claude,
    };
    let reply = hub.api.org(update.clone()).await.unwrap();
    let OrgReply::BackendCliVersions { versions: started } = reply else {
        panic!("{reply:?}")
    };
    assert_eq!(started[0].update, Some(CliUpdate::Running));
    hub.api.org(update).await.unwrap();
    tokio::time::timeout(Duration::from_secs(5), async {
        while claude.cli_updates() == 0 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("the update starts");

    gate.notify_one();
    let done = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let now = versions(&hub).await;
            if now[0].update != Some(CliUpdate::Running) {
                return now;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("the update finishes");
    assert_eq!(
        claude.cli_updates(),
        1,
        "a second request while it ran started nothing"
    );
    assert_eq!(
        done[0].update,
        Some(CliUpdate::Done {
            version: Some("2.1.357".into())
        })
    );
    assert_eq!(done[0].installed.as_deref(), Some("2.1.357"));
    assert!(!done[0].update_available());
}

#[tokio::test]
async fn a_failed_or_impossible_update_is_reported() {
    let hub = TestHub::start().await;
    let clock = Arc::new(hub.clock.clone());
    let codex = Arc::new(ScriptedBackend::new(BackendKind::Codex, clock.clone()));
    codex.set_probe(probe(Some("0.166.0")));
    codex.set_cli_update(
        Err(BackendError::Failed(
            "codex update failed: permission denied".into(),
        )),
        None,
    );
    let agy = Arc::new(ScriptedBackend::new(BackendKind::Antigravity, clock));
    let hub = TestHub::around(
        hub.core.with_backends(vec![codex.clone(), agy.clone()]),
        hub.clock,
    )
    .await;

    let refused = hub
        .api
        .org(OrgRequest::UpdateBackendCli {
            backend: BackendKind::Antigravity,
        })
        .await;
    assert!(matches!(refused, Err(ApiError::Invalid(_))), "{refused:?}");
    let missing = hub
        .api
        .org(OrgRequest::UpdateBackendCli {
            backend: BackendKind::Opencode,
        })
        .await;
    assert!(matches!(missing, Err(ApiError::NotFound(_))), "{missing:?}");
    assert_eq!(agy.cli_updates(), 0);

    hub.api
        .org(OrgRequest::UpdateBackendCli {
            backend: BackendKind::Codex,
        })
        .await
        .unwrap();
    let failed = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let now = versions(&hub).await;
            if now[0].update != Some(CliUpdate::Running) {
                return now;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("the update finishes");
    assert_eq!(
        failed[0].update,
        Some(CliUpdate::Failed {
            error: "backend failed: codex update failed: permission denied".into()
        })
    );
    assert_eq!(failed[0].installed.as_deref(), Some("0.166.0"));
}

/// An update command that succeeds on a channel with nothing newer (a stable
/// channel, or a package-manager install) reports the version the CLI still
/// has, so the client can say it did not move instead of "Updated".
#[tokio::test]
async fn an_update_that_leaves_the_version_reports_it_unchanged() {
    let hub = TestHub::start().await;
    let clock = Arc::new(hub.clock.clone());
    let claude = Arc::new(ScriptedBackend::new(BackendKind::Claude, clock));
    claude.set_probe(probe(Some("2.1.352")));
    claude.set_cli_latest(Ok(Some("2.1.357".into())));
    claude.set_cli_update(Ok("2.1.352".into()), None);
    let hub = TestHub::around(hub.core.with_backends(vec![claude.clone()]), hub.clock).await;

    hub.api
        .org(OrgRequest::UpdateBackendCli {
            backend: BackendKind::Claude,
        })
        .await
        .unwrap();
    let done = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let now = versions(&hub).await;
            if now[0].update != Some(CliUpdate::Running) {
                return now;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("the update finishes");
    assert_eq!(claude.cli_updates(), 1);
    assert_eq!(
        done[0].update,
        Some(CliUpdate::Done {
            version: Some("2.1.352".into())
        })
    );
    assert!(done[0].update_available(), "the newer version is still out");
}
