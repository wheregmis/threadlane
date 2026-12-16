use threadlane_core::skill_import::{SkillBundle, SkillPin};
use threadlane_core::store::{StoreError, StoreResult};

use crate::HubDb;
use crate::db::{exec, query_all, query_one, query_opt};
use crate::row::{Cols, json_text, params};

const MAX_PINS: i64 = 32;

impl HubDb {
    /// Returns the space's pins without reading the archived bundle bytes.
    ///
    /// # Errors
    /// The database or stored metadata could not be read.
    pub async fn skill_pins(&self) -> StoreResult<Vec<SkillPin>> {
        query_all(
            &self.db.reader()?,
            "SELECT summary FROM skill_pins ORDER BY repository, path",
            (),
            |row| decode(&Cols(row).text(0)?),
        )
        .await
    }

    /// Saves the reviewed content only if the previous pin still matches.
    ///
    /// # Errors
    /// A different pin is current, the space is full, or the database failed.
    pub async fn pin_skill_bundle(
        &self,
        pin: &SkillPin,
        expected: Option<&str>,
        bundle: &SkillBundle,
    ) -> StoreResult<()> {
        let summary = json_text(pin)?;
        let content = json_text(bundle)?;
        let tx = self.db.begin().await?;
        let repository = pin.source.repository.as_str();
        let path = pin.source.path.as_str();
        let current = query_opt(
            tx.conn(),
            "SELECT review FROM skill_pins WHERE repository = ?1 AND path = ?2",
            params![repository, path],
            |row| Cols(row).text(0),
        )
        .await?;
        if current.as_deref() == Some(pin.review.as_str()) {
            return Ok(());
        }
        if current.as_deref() != expected {
            return Err(stale());
        }
        if current.is_none()
            && query_one(tx.conn(), "SELECT COUNT(*) FROM skill_pins", (), |row| {
                Cols(row).i64(0)
            })
            .await?
                >= MAX_PINS
        {
            return Err(StoreError::Invalid(format!(
                "a space can pin up to {MAX_PINS} bundles"
            )));
        }
        exec(
            tx.conn(),
            "INSERT INTO skill_pins (repository, path, review, summary, bundle)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (repository, path) DO UPDATE SET
                review = excluded.review, summary = excluded.summary, bundle = excluded.bundle",
            params![repository, path, pin.review.as_str(), summary, content],
        )
        .await?;
        tx.commit().await
    }

    /// Stops tracking exactly this pin. Installed files are not touched.
    ///
    /// # Errors
    /// The pin changed or could not be removed.
    pub async fn unpin_skill_bundle(&self, review: &str) -> StoreResult<()> {
        let tx = self.db.begin().await?;
        if query_opt(
            tx.conn(),
            "DELETE FROM skill_pins WHERE review = ?1 RETURNING review",
            params![review],
            |row| Cols(row).text(0),
        )
        .await?
        .is_none()
        {
            return Err(stale());
        }
        tx.commit().await
    }

    /// Reads the reviewed bytes only while that review is the active pin.
    ///
    /// # Errors
    /// The pin changed or the stored bundle could not be read.
    pub async fn pinned_skill_bundle(&self, review: &str) -> StoreResult<SkillBundle> {
        query_opt(
            &self.db.reader()?,
            "SELECT bundle FROM skill_pins WHERE review = ?1",
            params![review],
            |row| decode(&Cols(row).text(0)?),
        )
        .await?
        .ok_or_else(stale)
    }
}

fn stale() -> StoreError {
    StoreError::Invalid("the space's pin changed; refresh before trying again".to_owned())
}

fn decode<T: serde::de::DeserializeOwned>(text: &str) -> StoreResult<T> {
    serde_json::from_str(text).map_err(|error| StoreError::Database(error.to_string()))
}
