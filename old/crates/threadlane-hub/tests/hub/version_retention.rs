//! Old versions of notes, skills and instructions are pruned under the
//! space's version retention: the newest ones and the last day's are kept.

use std::time::Duration;

use threadlane_core::client::{ApiError, OrgReply, OrgRequest};
use threadlane_core::store::MemoryStore;
use threadlane_core::time::Clock;

use crate::common::TestHub;

const DAY: Duration = Duration::from_secs(24 * 60 * 60);
const SKILL: &str = "space/skills/rust-pr-review.md";

async fn set(hub: &TestHub, versions: u32) -> Result<u32, ApiError> {
    match hub
        .api
        .org(OrgRequest::SetVersionRetention { versions })
        .await?
    {
        OrgReply::VersionRetention { versions } => Ok(versions),
        other => panic!("expected the version retention, got {other:?}"),
    }
}

async fn kept(hub: &TestHub) -> Vec<i64> {
    hub.db
        .history(SKILL)
        .await
        .unwrap()
        .into_iter()
        .map(|file| file.version)
        .collect()
}

#[tokio::test]
async fn the_sweep_keeps_the_newest_versions_and_a_lower_setting_applies_at_once() {
    let hub = TestHub::start().await;
    match hub.api.org(OrgRequest::VersionRetention).await.unwrap() {
        OrgReply::VersionRetention { versions } => {
            assert_eq!(versions, threadlane_store::DEFAULT_KEEP_VERSIONS);
        }
        other => panic!("expected the version retention, got {other:?}"),
    }
    for n in 1..=30 {
        hub.db
            .write_by_owner(SKILL, &format!("# Review\nVersion {n}"), hub.clock.now())
            .await
            .unwrap();
    }
    hub.core.sweep_once().await.unwrap();
    assert_eq!(kept(&hub).await.len(), 30, "all from the last day");

    hub.clock.advance(DAY * 2);
    hub.core.sweep_once().await.unwrap();
    assert_eq!(kept(&hub).await, (11..=30).collect::<Vec<_>>());

    assert_eq!(set(&hub, 5).await.unwrap(), 5);
    assert_eq!(kept(&hub).await, (26..=30).collect::<Vec<_>>());
    let live = hub.db.read(SKILL).await.unwrap().unwrap();
    assert_eq!(live.version, 30);

    let refused = set(&hub, threadlane_store::MAX_KEEP_VERSIONS + 1).await;
    assert!(matches!(refused, Err(ApiError::Invalid(_))));

    // Off keeps everything written from now on.
    assert_eq!(set(&hub, 0).await.unwrap(), 0);
    for n in 31..=40 {
        hub.db
            .write_by_owner(SKILL, &format!("# Review\nVersion {n}"), hub.clock.now())
            .await
            .unwrap();
    }
    hub.clock.advance(DAY * 2 + Duration::from_secs(60 * 60));
    hub.core.sweep_once().await.unwrap();
    assert_eq!(kept(&hub).await.len(), 15);
}
