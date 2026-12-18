//! Schema migrations, tracked with `PRAGMA user_version`.

use threadlane_core::store::{StoreError, StoreResult};

use crate::db::{Db, db_err, query_one};
use crate::row::Cols;

/// Every migration, in order. Index `i` brings the schema to version `i + 1`.
pub(crate) const MIGRATIONS: &[&str] = &[
    include_str!("../migrations/0001_initial.sql"),
    include_str!("../migrations/0002_decision_outcome.sql"),
    include_str!("../migrations/0003_memory_call.sql"),
    include_str!("../migrations/0004_timer_requested.sql"),
    include_str!("../migrations/0005_standing_rule_uses.sql"),
    include_str!("../migrations/0006_permissions.sql"),
    include_str!("../migrations/0007_delivery.sql"),
    include_str!("../migrations/0008_operations.sql"),
    include_str!("../migrations/0009_dreaming.sql"),
    include_str!("../migrations/0010_project_archive.sql"),
    include_str!("../migrations/0011_project_deletion.sql"),
    include_str!("../migrations/0012_merge_refusals.sql"),
    include_str!("../migrations/0013_space_lead_ask.sql"),
    include_str!("../migrations/0014_agent_deletion.sql"),
    include_str!("../migrations/0015_follow_up_ask.sql"),
    include_str!("../migrations/0016_task_review.sql"),
    include_str!("../migrations/0017_machine_slots.sql"),
    include_str!("../migrations/0018_github_reviews.sql"),
    include_str!("../migrations/0019_decision_reminded.sql"),
    include_str!("../migrations/0020_run_lookup.sql"),
    include_str!("../migrations/0021_agent_skills.sql"),
    include_str!("../migrations/0022_review_recipe.sql"),
    include_str!("../migrations/0023_routine_missed_grace.sql"),
    include_str!("../migrations/0024_project_workflow.sql"),
    include_str!("../migrations/0025_pr_review_tasks.sql"),
    include_str!("../migrations/0026_dream_work.sql"),
    include_str!("../migrations/0027_publication_blocker.sql"),
    include_str!("../migrations/0028_run_model.sql"),
    include_str!("../migrations/0029_space_paused.sql"),
    include_str!("../migrations/0031_review_configuration_failure.sql"),
    include_str!("../migrations/0032_hot_path_indexes.sql"),
    include_str!("../migrations/0033_project_mode.sql"),
    include_str!("../migrations/0034_decision_urgent.sql"),
    include_str!("../migrations/0035_drop_task_indexes.sql"),
    include_str!("../migrations/0036_task_pruning.sql"),
    include_str!("../migrations/0037_playbooks.sql"),
    include_str!("../migrations/0038_task_start_patches.sql"),
    include_str!("../migrations/0039_worker_enrollment.sql"),
    include_str!("../migrations/0040_space_worker_pool.sql"),
    include_str!("../migrations/0041_worker_memberships.sql"),
    include_str!("../migrations/0042_task_backend_override.sql"),
    include_str!("../migrations/0043_machine_usage.sql"),
    include_str!("../migrations/0044_task_archive.sql"),
    include_str!("../migrations/0045_reply_streaming.sql"),
    include_str!("../migrations/0046_worker_paused.sql"),
    include_str!("../migrations/0047_reference_links.sql"),
    include_str!("../migrations/0048_routine_pr_watch.sql"),
    include_str!("../migrations/0049_version_retention.sql"),
    include_str!("../migrations/0050_run_failure_category.sql"),
    include_str!("../migrations/0051_memory_file_publisher.sql"),
    include_str!("../migrations/0052_run_kept_work.sql"),
    include_str!("../migrations/0053_skill_pins.sql"),
    include_str!("../migrations/0054_primary_service.sql"),
    include_str!("../migrations/0055_lead_triage.sql"),
    include_str!("../migrations/0056_triage_backend.sql"),
    include_str!("../migrations/0057_space_triage.sql"),
];

/// The schema version this build expects.
pub const SCHEMA_VERSION: i64 = MIGRATIONS.len() as i64;

pub(crate) async fn run(db: &Db) -> StoreResult<()> {
    let reader = db.reader()?;
    let current = query_one(&reader, "PRAGMA user_version", (), |row| Cols(row).i64(0)).await?;
    if current > SCHEMA_VERSION {
        return Err(StoreError::Invalid(format!(
            "database schema version {current} is newer than this build ({SCHEMA_VERSION})"
        )));
    }
    for (index, sql) in MIGRATIONS.iter().enumerate().skip(current as usize) {
        let version = index as i64 + 1;
        let tx = db.begin().await?;
        tx.conn().execute_batch(sql).await.map_err(db_err)?;
        tx.conn()
            .execute(&format!("PRAGMA user_version = {version}"), ())
            .await
            .map_err(db_err)?;
        tx.commit().await?;
        tracing::info!(version, "applied schema migration");
    }
    Ok(())
}
