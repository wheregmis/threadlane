//! [`MachineStore`] on the hub database (Plan.md §5.3).

use async_trait::async_trait;
use threadlane_core::backend::merge_usage;
use threadlane_core::ids::{MachineId, ProjectId};
use threadlane_core::model::{
    Account, BackendKind, Lease, Machine, MachineReport, MachineStatus, MachineTrust, NewMachine,
    ReportedUsage, WorkerPause,
};
use threadlane_core::store::{MachineStore, StoreError, StoreResult};
use threadlane_core::time::Timestamp;
use turso::Row;

use crate::HubDb;
use crate::db::{exec, query_all, query_one, query_opt};
use crate::inbox::check_lease;
use crate::row::{Cols, json_text, opt_raw, opt_ts, params};

const MACHINE_FIELDS: &str = "id, name, endpoint_id, is_hub, trust, status, last_seen,
    capabilities, backends, gh_login, COALESCE(slot_limit, max_parallel), load,
    COALESCE(usage, '[]')";

/// Lead lanes leased to the machine; follows [`MACHINE_FIELDS`] in listings.
const LEADS: &str = "(SELECT COUNT(*) FROM lanes
    WHERE lanes.lease_owner = machines.id AND lanes.kind = 'lead')";

const APP_PAIRING: &str = "EXISTS (SELECT 1 FROM worker_memberships w
    WHERE w.machine_id = machines.id AND w.source = 'app')";

/// Every column [`decode_listed_machine`] reads. A paused worker drains while
/// it holds a lease that is live at `now`: an expired one can no longer be
/// renewed, so it must not keep the worker draining.
fn listed_fields(now: Timestamp) -> String {
    let now = now.as_millis();
    format!(
        "{MACHINE_FIELDS}, {LEADS}, {APP_PAIRING},
         CASE WHEN paused = 0 THEN NULL
              WHEN EXISTS (SELECT 1 FROM lanes WHERE lanes.lease_owner = machines.id
                  AND lanes.lease_expires_at > {now}) THEN 'draining'
              ELSE 'paused' END,
         EXISTS (SELECT 1 FROM worker_memberships w WHERE w.machine_id = machines.id)"
    )
}

fn decode_machine(row: &Row) -> StoreResult<Machine> {
    decode_machine_with(row, 0, false, None, false)
}

fn decode_listed_machine(row: &Row) -> StoreResult<Machine> {
    let c = Cols(row);
    decode_machine_with(row, c.u32(13)?, c.bool(14)?, c.opt_parse(15)?, c.bool(16)?)
}

fn decode_machine_with(
    row: &Row,
    leads: u32,
    app_paired: bool,
    pause: Option<WorkerPause>,
    enrolled: bool,
) -> StoreResult<Machine> {
    let c = Cols(row);
    Ok(Machine {
        id: c.id(0)?,
        name: c.text(1)?,
        endpoint_id: c.text(2)?,
        is_hub: c.bool(3)?,
        app_paired,
        trust: c.parse(4)?,
        status: c.parse(5)?,
        last_seen: c.opt_ts(6)?,
        capabilities: c.json(7)?,
        backends: c.json(8)?,
        gh_login: c.bool(9)?,
        max_parallel: c.u32(10)?,
        load: c.u32(11)?,
        usage: c.de(12)?,
        leads,
        enrolled,
        pause,
    })
}

const ACCOUNT_FIELDS: &str = "id, label, backend, max_parallel, cooldown_until";

fn decode_account(row: &Row) -> StoreResult<Account> {
    let c = Cols(row);
    Ok(Account {
        id: c.id(0)?,
        label: c.text(1)?,
        backend: c.parse(2)?,
        max_parallel: c.opt_u32(3)?,
        cooldown_until: c.opt_ts(4)?,
    })
}

/// The account with this label, created if new, inside the caller's
/// transaction.
async fn ensure_account_in(
    conn: &turso::Connection,
    label: &str,
    backend: BackendKind,
) -> StoreResult<Account> {
    let existing = query_opt(
        conn,
        &format!("SELECT {ACCOUNT_FIELDS} FROM accounts WHERE label = ?1"),
        params![label],
        decode_account,
    )
    .await?;
    let account = match existing {
        Some(account) if account.backend == backend => account,
        Some(account) => {
            return Err(StoreError::Conflict(format!(
                "account {label} is a {} account, not {backend}",
                account.backend
            )));
        }
        None => query_one(
            conn,
            &format!(
                "INSERT INTO accounts (label, backend) VALUES (?1, ?2) RETURNING {ACCOUNT_FIELDS}"
            ),
            params![label, backend.as_str()],
            decode_account,
        )
        .await?,
    };
    Ok(account)
}

#[async_trait]
impl MachineStore for HubDb {
    async fn register_machine(&self, machine: &NewMachine) -> StoreResult<Machine> {
        let tx = self.db.begin().await?;
        let created = query_one(
            tx.conn(),
            &format!(
                "INSERT INTO machines (name, endpoint_id, is_hub, trust, status, max_parallel)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6) RETURNING {MACHINE_FIELDS}"
            ),
            params![
                machine.name.as_str(),
                machine.endpoint_id.as_str(),
                machine.is_hub,
                machine.trust.as_str(),
                MachineStatus::Offline.as_str(),
                i64::from(machine.max_parallel),
            ],
            decode_machine,
        )
        .await?;
        tx.commit().await?;
        Ok(created)
    }

    async fn machine(&self, id: MachineId) -> StoreResult<Option<Machine>> {
        let conn = self.db.reader()?;
        query_opt(
            &conn,
            &format!(
                "SELECT {} FROM machines WHERE id = ?1",
                listed_fields(self.now())
            ),
            params![id.get()],
            decode_listed_machine,
        )
        .await
    }

    async fn machine_by_endpoint(&self, endpoint_id: &str) -> StoreResult<Option<Machine>> {
        let conn = self.db.reader()?;
        query_opt(
            &conn,
            &format!(
                "SELECT {} FROM machines WHERE endpoint_id = ?1",
                listed_fields(self.now())
            ),
            params![endpoint_id],
            decode_listed_machine,
        )
        .await
    }

    async fn machines(&self) -> StoreResult<Vec<Machine>> {
        let conn = self.db.reader()?;
        query_all(
            &conn,
            &format!(
                "SELECT {} FROM machines ORDER BY id",
                listed_fields(self.now())
            ),
            (),
            decode_listed_machine,
        )
        .await
    }

    async fn report(
        &self,
        id: MachineId,
        report: &MachineReport,
        now: Timestamp,
    ) -> StoreResult<()> {
        let tx = self.db.begin().await?;
        let previous: Vec<ReportedUsage> = query_opt(
            tx.conn(),
            "SELECT COALESCE(usage, '[]') FROM machines WHERE id = ?1",
            params![id.get()],
            |row| Cols(row).de(0),
        )
        .await?
        .unwrap_or_default();
        let usage = merge_usage(&previous, &report.backends, now);
        let changed = exec(
            tx.conn(),
            "UPDATE machines SET capabilities = ?1, backends = ?2, gh_login = ?3, load = ?4,
                 last_seen = ?5, max_parallel = COALESCE(?7, max_parallel), usage = ?8,
                 status = CASE WHEN status = 'offline' THEN 'online' ELSE status END
             WHERE id = ?6 AND status != 'revoked'",
            params![
                json_text(&report.capabilities)?,
                json_text(&report.backends)?,
                report.gh_login,
                i64::from(report.load),
                now.as_millis(),
                id.get(),
                report.capabilities["max_parallel"]
                    .as_u64()
                    .and_then(|n| u32::try_from(n).ok())
                    .filter(|n| *n > 0)
                    .map(i64::from),
                json_text(&usage)?,
            ],
        )
        .await?;
        if changed != 1 {
            return Err(StoreError::Conflict(format!(
                "machine {id} is unknown or revoked"
            )));
        }
        tx.commit().await
    }

    async fn set_machine_slots(&self, id: MachineId, slots: u32) -> StoreResult<()> {
        if slots == 0 {
            return Err(StoreError::Invalid("run slots must be positive".into()));
        }
        let tx = self.db.begin().await?;
        let changed = exec(
            tx.conn(),
            "UPDATE machines SET slot_limit = ?2 WHERE id = ?1",
            params![id.get(), i64::from(slots)],
        )
        .await?;
        if changed != 1 {
            return Err(StoreError::Invalid(format!("machine {id} is missing")));
        }
        tx.commit().await
    }

    async fn set_machine_status(&self, id: MachineId, status: MachineStatus) -> StoreResult<()> {
        let tx = self.db.begin().await?;
        let changed = exec(
            tx.conn(),
            "UPDATE machines SET status = ?1 WHERE id = ?2",
            params![status.as_str(), id.get()],
        )
        .await?;
        if changed != 1 {
            return Err(StoreError::not_found("machine", id));
        }
        tx.commit().await
    }

    async fn ensure_account(&self, label: &str, backend: BackendKind) -> StoreResult<Account> {
        let tx = self.db.begin().await?;
        let account = ensure_account_in(tx.conn(), label, backend).await?;
        tx.commit().await?;
        Ok(account)
    }

    async fn cool_down(
        &self,
        lease: &Lease,
        label: &str,
        backend: BackendKind,
        until: Timestamp,
    ) -> StoreResult<Account> {
        let tx = self.db.begin().await?;
        check_lease(tx.conn(), lease).await?;
        let account = ensure_account_in(tx.conn(), label, backend).await?;
        let cooled = query_one(
            tx.conn(),
            &format!(
                "UPDATE accounts SET cooldown_until = MAX(COALESCE(cooldown_until, 0), ?1)
                 WHERE id = ?2 RETURNING {ACCOUNT_FIELDS}"
            ),
            params![until.as_millis(), account.id.get()],
            decode_account,
        )
        .await?;
        tx.commit().await?;
        Ok(cooled)
    }

    async fn accounts(&self) -> StoreResult<Vec<Account>> {
        let conn = self.db.reader()?;
        query_all(
            &conn,
            &format!("SELECT {ACCOUNT_FIELDS} FROM accounts ORDER BY id"),
            (),
            decode_account,
        )
        .await
    }

    async fn set_cooldown(&self, label: &str, until: Option<Timestamp>) -> StoreResult<()> {
        let tx = self.db.begin().await?;
        let changed = exec(
            tx.conn(),
            "UPDATE accounts SET cooldown_until = ?1 WHERE label = ?2",
            params![opt_ts(until), label],
        )
        .await?;
        if changed != 1 {
            return Err(StoreError::not_found("account", label));
        }
        tx.commit().await
    }
}

impl HubDb {
    /// The machines placement may give a new task of `project`, offline ones
    /// included (#882): its pinned worker when it has one, else the hub's own
    /// runners and the space's pooled workers. Revoked and draining machines
    /// take no new work and are left out, and so is a paused pooled worker. A
    /// paused pinned worker stays: the project's tasks wait for it (#885). A
    /// task's earlier worktree still wins at placement; this does not look at
    /// it.
    pub async fn eligible_machines(&self, project: ProjectId) -> StoreResult<Vec<Machine>> {
        let conn = self.db.reader()?;
        query_all(
            &conn,
            &format!(
                "SELECT {} FROM machines
                 WHERE status NOT IN ('revoked', 'draining')
                 AND COALESCE(
                     machines.id = (SELECT COALESCE(
                         (SELECT machine_id FROM worker_memberships WHERE project_id = p.id),
                         (SELECT machine_id FROM worker_memberships WHERE config_project = p.name))
                         FROM projects p WHERE p.id = ?1),
                     endpoint_id NOT LIKE 'runner:%'
                     OR (paused = 0 AND EXISTS (SELECT 1 FROM worker_memberships w
                         WHERE w.machine_id = machines.id AND w.source = 'app'
                         AND w.project_id IS NULL)))
                 ORDER BY is_hub DESC, id",
                listed_fields(self.now())
            ),
            params![project.get()],
            decode_listed_machine,
        )
        .await
    }

    /// Mark only stale remote workers offline; fresh reports win in the same transaction.
    pub async fn mark_remote_workers_offline(&self, cutoff: Timestamp) -> StoreResult<()> {
        let tx = self.db.begin().await?;
        exec(
            tx.conn(),
            "UPDATE machines SET status = 'offline', load = 0
            WHERE endpoint_id LIKE 'runner:%' AND status = 'online' AND last_seen <= ?1",
            params![cutoff.as_millis()],
        )
        .await?;
        tx.commit().await?;
        Ok(())
    }
}

impl HubDb {
    /// Replaces config-derived pins without affecting app-paired workers or worktrees.
    pub async fn set_configured_workers(&self, pins: &[(String, MachineId)]) -> StoreResult<()> {
        let tx = self.db.begin().await?;
        let conn = tx.conn();
        exec(
            conn,
            "DELETE FROM worker_memberships WHERE source = 'config'",
            (),
        )
        .await?;
        for (project, machine) in pins {
            exec(
                conn,
                "INSERT INTO worker_memberships (machine_id, source, config_project)
                VALUES (?1, 'config', ?2)",
                params![machine.get(), project.as_str()],
            )
            .await?;
        }
        tx.commit().await
    }

    /// Replaces the active invite for this scope; None is the shared pool.
    pub async fn issue_worker_enrollment(
        &self,
        project: Option<ProjectId>,
        hash: &str,
        expires: Timestamp,
        now: Timestamp,
    ) -> StoreResult<()> {
        self.issue_worker_enrollment_as(project, MachineTrust::Trusted, hash, expires, now)
            .await
    }

    /// As [`Self::issue_worker_enrollment`], for a worker admitted with
    /// `trust`. A guest is only ever invited for one project.
    pub async fn issue_worker_enrollment_as(
        &self,
        project: Option<ProjectId>,
        trust: MachineTrust,
        hash: &str,
        expires: Timestamp,
        now: Timestamp,
    ) -> StoreResult<()> {
        if trust == MachineTrust::Guest && project.is_none() {
            return Err(StoreError::Invalid(
                "A guest worker is invited for one project only.".into(),
            ));
        }
        let tx = self.db.begin().await?;
        let conn = tx.conn();
        if let Some(project) = project {
            let free = query_opt(
                conn,
                "SELECT p.archived_at IS NULL AND NOT EXISTS (
                    SELECT 1 FROM worker_memberships w
                    WHERE w.project_id = p.id OR w.config_project = p.name)
                 FROM projects p WHERE p.id = ?1",
                params![project.get()],
                |row| Cols(row).bool(0),
            )
            .await?;
            if free != Some(true) {
                return Err(StoreError::Conflict(
                    "Project is unavailable or already has a worker.".into(),
                ));
            }
        }
        exec(
            conn,
            "DELETE FROM worker_enrollment_invites WHERE project_id IS ?1 OR expires_at <= ?2",
            params![opt_raw(project, ProjectId::get), now.as_millis()],
        )
        .await?;
        exec(
            conn,
            "INSERT INTO worker_enrollment_invites (secret_hash, project_id, expires_at, trust)
             VALUES (?1, ?2, ?3, ?4)",
            params![
                hash,
                opt_raw(project, ProjectId::get),
                expires.as_millis(),
                trust.as_str()
            ],
        )
        .await?;
        tx.commit().await
    }

    /// Consumes the single-use invite and admits its worker as one transaction.
    pub async fn redeem_worker_invite(
        &self,
        hash: &str,
        endpoint: &str,
        now: Timestamp,
    ) -> StoreResult<()> {
        let tx = self.db.begin().await?;
        let conn = tx.conn();
        let owner_key = endpoint
            .strip_prefix("runner:")
            .ok_or_else(|| StoreError::Invalid("Not a runner identity".into()))?;
        if query_one(
            conn,
            "SELECT EXISTS (SELECT 1 FROM admitted_keys WHERE endpoint_id = ?1)",
            params![owner_key],
            |r| Cols(r).bool(0),
        )
        .await?
        {
            return Err(StoreError::Conflict(
                "Key already belongs to a client".into(),
            ));
        }
        if query_one(
            conn,
            "SELECT EXISTS (SELECT 1 FROM machines WHERE endpoint_id = ?1)",
            params![endpoint],
            |r| Cols(r).bool(0),
        )
        .await?
        {
            return Err(StoreError::Invalid(
                "This worker key has already been registered. If the machine was removed, use a fresh worker data directory.".to_owned()));
        }
        let (project, name, trust) = query_opt(
            conn,
            "SELECT i.project_id, p.name, i.trust FROM worker_enrollment_invites i
             LEFT JOIN projects p ON p.id = i.project_id
             WHERE i.secret_hash = ?1 AND i.expires_at > ?2
             AND (i.project_id IS NULL OR (p.id IS NOT NULL AND p.archived_at IS NULL
             AND NOT EXISTS (SELECT 1 FROM worker_memberships w
                 WHERE w.project_id = p.id OR w.config_project = p.name)))",
            params![hash, now.as_millis()],
            |row| {
                let c = Cols(row);
                Ok((c.opt_id::<ProjectId>(0)?, c.opt_text(1)?, c.text(2)?))
            },
        )
        .await?
        .ok_or_else(|| StoreError::Conflict("Worker invitation is not valid.".into()))?;
        let name = name.map_or_else(
            || {
                format!(
                    "Space worker {}",
                    owner_key.chars().take(8).collect::<String>()
                )
            },
            |name| format!("{name} worker"),
        );
        let worker = query_one(
            conn,
            "INSERT INTO machines
            (name, endpoint_id, is_hub, trust, status, max_parallel)
            VALUES (?1, ?2, 0, ?3, 'offline', 1) RETURNING id",
            params![name, endpoint, trust],
            |row| Cols(row).i64(0),
        )
        .await?;
        exec(
            conn,
            "INSERT INTO worker_memberships (machine_id, source, project_id)
             VALUES (?1, 'app', ?2)",
            params![worker, opt_raw(project, ProjectId::get)],
        )
        .await?;
        exec(
            conn,
            "DELETE FROM worker_enrollment_invites WHERE secret_hash = ?1",
            params![hash],
        )
        .await?;
        tx.commit().await
    }

    /// Paired worker for new tasks (existing tasks are not migrated).
    pub async fn project_worker(&self, project: ProjectId) -> StoreResult<Option<MachineId>> {
        query_opt(
            &self.db.reader()?,
            "SELECT machine_id FROM worker_memberships WHERE project_id = ?1",
            params![project.get()],
            |r| Cols(r).id(0),
        )
        .await
    }

    /// Whether this runner can claim tasks from any unpinned project in this space.
    pub async fn is_space_worker(&self, machine: MachineId) -> StoreResult<bool> {
        query_one(
            &self.db.reader()?,
            "SELECT EXISTS (SELECT 1 FROM worker_memberships
                WHERE machine_id = ?1 AND source = 'app' AND project_id IS NULL)",
            params![machine.get()],
            |r| Cols(r).bool(0),
        )
        .await
    }

    /// Whether a network runner is admitted (app or current config).
    pub async fn worker_admitted(&self, machine: MachineId) -> StoreResult<bool> {
        query_one(
            &self.db.reader()?,
            "SELECT EXISTS (SELECT 1 FROM worker_memberships WHERE machine_id = ?1)",
            params![machine.get()],
            |r| Cols(r).bool(0),
        )
        .await
    }

    /// Pauses new leases for an enrolled worker in this space, or resumes it,
    /// and returns how far the pause has got (#885). It commits in the same
    /// write order as leases: none is granted to the worker afterwards, and
    /// the ones it holds stay valid and renewable.
    pub async fn set_worker_paused(
        &self,
        machine: MachineId,
        paused: bool,
    ) -> StoreResult<Option<WorkerPause>> {
        let tx = self.db.begin().await?;
        let changed = exec(
            tx.conn(),
            "UPDATE machines SET paused = ?2 WHERE id = ?1 AND status != 'revoked'
             AND EXISTS (SELECT 1 FROM worker_memberships w WHERE w.machine_id = machines.id)",
            params![machine.get(), paused],
        )
        .await?;
        if changed != 1 {
            return Err(StoreError::not_found("paired worker", machine));
        }
        if !paused {
            // Nothing may rewrite this reason soon, for example when the
            // worker's CLI logged out meanwhile.
            exec(
                tx.conn(),
                "UPDATE tasks SET waiting_reason = NULL WHERE waiting_reason =
                     (SELECT 'Waiting for ' || name || ' (paused)' FROM machines WHERE id = ?1)",
                params![machine.get()],
            )
            .await?;
        }
        let pause = query_one(
            tx.conn(),
            &format!(
                "SELECT {} FROM machines WHERE id = ?1",
                listed_fields(self.now())
            ),
            params![machine.get()],
            decode_listed_machine,
        )
        .await?
        .pause;
        tx.commit().await?;
        Ok(pause)
    }

    /// Revokes a paired worker and lets new tasks use the hub or a new runner.
    /// Existing tasks remain pinned to the revoked worker's worktrees.
    pub async fn revoke_paired_worker(&self, machine: MachineId) -> StoreResult<()> {
        let tx = self.db.begin().await?;
        let conn = tx.conn();
        let removed = exec(
            conn,
            "DELETE FROM worker_memberships WHERE machine_id = ?1 AND source = 'app'",
            params![machine.get()],
        )
        .await?;
        if removed == 0 {
            return Err(StoreError::not_found("paired worker", machine));
        }
        exec(
            conn,
            "UPDATE machines SET status = 'revoked', load = 0 WHERE id = ?1",
            params![machine.get()],
        )
        .await?;
        tx.commit().await
    }
}
