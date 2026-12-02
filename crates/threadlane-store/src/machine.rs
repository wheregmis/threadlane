//! [`MachineStore`] on the hub database (Plan.md §5.3).

use async_trait::async_trait;
use threadlane_core::ids::{MachineId, ProjectId};
use threadlane_core::model::{
    Account, BackendKind, Lease, Machine, MachineReport, MachineStatus, NewMachine,
};
use threadlane_core::store::{MachineStore, StoreError, StoreResult};
use threadlane_core::time::Timestamp;
use turso::Row;

use crate::HubDb;
use crate::db::{exec, query_all, query_one, query_opt};
use crate::inbox::check_lease;
use crate::row::{Cols, json_text, opt_ts, params};

const MACHINE_FIELDS: &str = "id, name, endpoint_id, is_hub, trust, status, last_seen,
    capabilities, backends, gh_login, COALESCE(slot_limit, max_parallel), load";

const APP_PAIRING: &str = "EXISTS (SELECT 1 FROM paired_workers w WHERE w.machine_id = machines.id)
     OR EXISTS (SELECT 1 FROM space_workers w WHERE w.machine_id = machines.id)";

fn decode_machine(row: &Row) -> StoreResult<Machine> {
    decode_machine_with_pairing(row, false)
}

fn decode_listed_machine(row: &Row) -> StoreResult<Machine> {
    decode_machine_with_pairing(row, Cols(row).bool(12)?)
}

fn decode_machine_with_pairing(row: &Row, app_paired: bool) -> StoreResult<Machine> {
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
            &format!("SELECT {MACHINE_FIELDS}, {APP_PAIRING} FROM machines WHERE id = ?1"),
            params![id.get()],
            decode_listed_machine,
        )
        .await
    }

    async fn machine_by_endpoint(&self, endpoint_id: &str) -> StoreResult<Option<Machine>> {
        let conn = self.db.reader()?;
        query_opt(
            &conn,
            &format!("SELECT {MACHINE_FIELDS}, {APP_PAIRING} FROM machines WHERE endpoint_id = ?1"),
            params![endpoint_id],
            decode_listed_machine,
        )
        .await
    }

    async fn machines(&self) -> StoreResult<Vec<Machine>> {
        let conn = self.db.reader()?;
        query_all(
            &conn,
            &format!("SELECT {MACHINE_FIELDS}, {APP_PAIRING} FROM machines ORDER BY id"),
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
        let changed = exec(
            tx.conn(),
            "UPDATE machines SET capabilities = ?1, backends = ?2, gh_login = ?3, load = ?4,
                 last_seen = ?5, max_parallel = COALESCE(?7, max_parallel),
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
    /// Issues one active invitation for a non-archived project without a paired worker.
    pub async fn issue_worker_invite(
        &self,
        project: ProjectId,
        hash: &str,
        expires: Timestamp,
        now: Timestamp,
    ) -> StoreResult<()> {
        let tx = self.db.begin().await?;
        let conn = tx.conn();
        let free = query_opt(
            conn,
            "SELECT archived_at IS NULL AND
            NOT EXISTS (SELECT 1 FROM paired_workers WHERE project_id = ?1)
            FROM projects WHERE id = ?1",
            params![project.get()],
            |row| Cols(row).bool(0),
        )
        .await?;
        if free != Some(true) {
            return Err(StoreError::Conflict(
                "Project is unavailable or already has a paired worker.".into(),
            ));
        }
        exec(
            conn,
            "DELETE FROM worker_invites WHERE project_id = ?1 OR expires_at <= ?2",
            params![project.get(), now.as_millis()],
        )
        .await?;
        exec(
            conn,
            "INSERT INTO worker_invites (secret_hash, project_id, expires_at) VALUES (?1, ?2, ?3)",
            params![hash, project.get(), expires.as_millis()],
        )
        .await?;
        tx.commit().await
    }

    /// Issues one pool invitation; a replacement does not affect project invitations.
    pub async fn issue_space_worker_invite(
        &self,
        hash: &str,
        expires: Timestamp,
    ) -> StoreResult<()> {
        let tx = self.db.begin().await?;
        let conn = tx.conn();
        exec(conn, "DELETE FROM space_worker_invites", ()).await?;
        exec(
            conn,
            "INSERT INTO space_worker_invites (secret_hash, expires_at) VALUES (?1, ?2)",
            params![hash, expires.as_millis()],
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
        let project = query_opt(
            conn,
            "SELECT p.id, p.name FROM worker_invites i JOIN projects p ON p.id = i.project_id
             WHERE i.secret_hash = ?1 AND i.expires_at > ?2 AND p.archived_at IS NULL
             AND NOT EXISTS (SELECT 1 FROM paired_workers WHERE project_id = p.id)",
            params![hash, now.as_millis()],
            |row| {
                let c = Cols(row);
                Ok((c.i64(0)?, c.text(1)?))
            },
        )
        .await?;
        let pool = project.is_none()
            && query_opt(
                conn,
                "SELECT 1 FROM space_worker_invites WHERE secret_hash = ?1 AND expires_at > ?2",
                params![hash, now.as_millis()],
                |row| Cols(row).i64(0),
            )
            .await?
            .is_some();
        if project.is_none() && !pool {
            return Err(StoreError::Conflict(
                "Worker invitation is not valid.".into(),
            ));
        }
        let name = match &project {
            Some((_, name)) => format!("{name} worker"),
            None => format!(
                "Space worker {}",
                owner_key.chars().take(8).collect::<String>()
            ),
        };
        let worker = query_one(
            conn,
            "INSERT INTO machines
            (name, endpoint_id, is_hub, trust, status, max_parallel)
            VALUES (?1, ?2, 0, 'trusted', 'offline', 1) RETURNING id",
            params![name, endpoint],
            |row| Cols(row).i64(0),
        )
        .await?;
        if let Some((project, _)) = project {
            exec(
                conn,
                "INSERT INTO paired_workers(project_id, machine_id) VALUES (?1, ?2)",
                params![project, worker],
            )
            .await?;
            exec(
                conn,
                "DELETE FROM worker_invites WHERE secret_hash = ?1",
                params![hash],
            )
            .await?;
        } else {
            exec(
                conn,
                "INSERT INTO space_workers(machine_id) VALUES (?1)",
                params![worker],
            )
            .await?;
            exec(
                conn,
                "DELETE FROM space_worker_invites WHERE secret_hash = ?1",
                params![hash],
            )
            .await?;
        }
        tx.commit().await
    }

    /// Paired worker for new tasks (existing tasks are not migrated).
    pub async fn project_worker(&self, project: ProjectId) -> StoreResult<Option<MachineId>> {
        query_opt(
            &self.db.reader()?,
            "SELECT machine_id FROM paired_workers WHERE project_id = ?1",
            params![project.get()],
            |r| Cols(r).id(0),
        )
        .await
    }

    /// Whether this runner can claim tasks from any unpinned project in this space.
    pub async fn is_space_worker(&self, machine: MachineId) -> StoreResult<bool> {
        query_one(
            &self.db.reader()?,
            "SELECT EXISTS (SELECT 1 FROM space_workers WHERE machine_id = ?1)",
            params![machine.get()],
            |r| Cols(r).bool(0),
        )
        .await
    }

    /// Whether a network runner has been persistently added from the app.
    pub async fn is_paired_worker(&self, machine: MachineId) -> StoreResult<bool> {
        query_one(
            &self.db.reader()?,
            "SELECT EXISTS (SELECT 1 FROM paired_workers WHERE machine_id = ?1)
                   OR EXISTS (SELECT 1 FROM space_workers WHERE machine_id = ?1)",
            params![machine.get()],
            |r| Cols(r).bool(0),
        )
        .await
    }

    /// Revokes a paired worker and lets new tasks use the hub or a new runner.
    /// Existing tasks remain pinned to the revoked worker's worktrees.
    pub async fn revoke_paired_worker(&self, machine: MachineId) -> StoreResult<()> {
        let tx = self.db.begin().await?;
        let conn = tx.conn();
        let scoped = exec(
            conn,
            "DELETE FROM paired_workers WHERE machine_id = ?1",
            params![machine.get()],
        )
        .await?;
        let pooled = exec(
            conn,
            "DELETE FROM space_workers WHERE machine_id = ?1",
            params![machine.get()],
        )
        .await?;
        if scoped + pooled == 0 {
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
