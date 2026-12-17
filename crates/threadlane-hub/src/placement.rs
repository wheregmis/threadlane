//! Ask the database to claim the first ready lane this runner may take.

use threadlane_core::link::LinkError;
use threadlane_core::model::{LaneKind, Lease};
use threadlane_core::runtime::steps::placement as step;
use threadlane_core::store::{InboxStore, StoreError};

use crate::error::link_error;
use crate::link::LocalLink;

impl LocalLink {
    pub(crate) async fn place(&self) -> Result<Option<Lease>, LinkError> {
        self.place_kind(None).await
    }

    /// Places one lane of `kind`, or of any kind for `None`.
    pub(crate) async fn place_kind(
        &self,
        kind: Option<LaneKind>,
    ) -> Result<Option<Lease>, LinkError> {
        let inner = &self.core.inner;
        let now = inner.clock.now();
        let lanes = inner.db.ready_lanes(now).await.map_err(link_error)?;
        if lanes.is_empty() {
            return Ok(None);
        }
        inner.hook.reach(step::AFTER_SELECT)?;
        for lane in lanes {
            if let Some(kind) = kind {
                let found = inner.db.lane(lane).await.map_err(link_error)?;
                if found.is_none_or(|found| found.kind != kind) {
                    continue;
                }
            }
            match inner
                .db
                .claim_ready_lane(lane, self.machine, now, inner.settings.lease_ttl)
                .await
            {
                Ok(Some(lease)) => {
                    inner.hook.reach(step::AFTER_GRANT)?;
                    return Ok(Some(lease));
                }
                Ok(None) | Err(StoreError::NotFound { kind: "lane", .. }) => continue,
                Err(error) => return Err(link_error(error)),
            }
        }
        Ok(None)
    }
}
