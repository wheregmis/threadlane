//! Read models for owner-facing project work. Results are scoped in the query.
use crate::row::json_text;
use crate::{
    HubDb,
    db::{query_all, query_one, query_opt},
    row::{Cols, opt_raw, params},
};
use serde_json::json;
use std::collections::HashMap;
use threadlane_core::attachment::ImageAttachment;
use threadlane_core::client::RunUsage;
use threadlane_core::ids::RunId;
use threadlane_core::ids::{EventId, LaneId, ProjectId, SessionId, TaskId, TimerId};
use threadlane_core::model::{DecisionKind, DecisionOption, NewDecision, Task};
use threadlane_core::store::{StoreError, StoreResult};
use threadlane_core::time::Timestamp;
use threadlane_core::work::{
    CacheUsage, Occurrence, OutputSource, ProjectOutput, RoutineRun, RoutineUsage, RunCursor,
    UsageGroup,
};
use turso::Connection;
use turso::Value;

#[cfg(test)]
mod tests;

/// CTEs ending in `run_usage(run_id,input,output,cost,cache_read)`: each run's usage from its latest
/// `finished` entry, for the runs of the sessions a preceding `scope(session_id)` CTE names.
/// Claude reports its cost, and Codex its tokens, as running totals for the session, so those
/// count the rise since the session's latest earlier report, or the whole value when the total
/// restarted lower. Codex includes cache reads in input; Claude reports new input, reads and writes
/// as separate counts. Measure Codex cache reuse only when both ends of the input delta also report
/// cache reads, so a missing counter can't look like a cache miss or span more runs than the input.
const RUN_USAGE: &str = "
  reports AS (
    SELECT r.id run_id, r.session_id, r.backend,
      json_extract(j.entry,'$.usage.usage.input_tokens') input,
      json_extract(j.entry,'$.usage.usage.cache_read_input_tokens') cache_read,
      json_extract(j.entry,'$.usage.usage.cache_creation_input_tokens') cache_write,
      json_extract(j.entry,'$.usage.usage.cached_input_tokens') cached,
      json_extract(j.entry,'$.usage.usage.output_tokens') output,
      json_extract(j.entry,'$.usage.total_cost_usd') cost
    FROM runs r JOIN journal j ON j.run_id=r.id AND j.seq=(
      SELECT MAX(seq) FROM journal WHERE run_id=r.id AND json_extract(entry,'$.type')='finished')
    WHERE r.session_id IN (SELECT session_id FROM scope)),
  counts AS (
    SELECT run_id, session_id, backend,
      CASE WHEN typeof(input)='integer' AND input>=0 THEN input
        + CASE WHEN typeof(cache_read)='integer' AND cache_read>=0 THEN cache_read ELSE 0 END
        + CASE WHEN typeof(cache_write)='integer' AND cache_write>=0 THEN cache_write ELSE 0 END
      END input,
      CASE
        WHEN backend='claude' AND typeof(cache_read)='integer' AND cache_read>=0 THEN cache_read
        WHEN backend='codex' AND typeof(cached)='integer' AND cached>=0 AND cached<=input THEN cached
      END cache_read,
      CASE WHEN typeof(output)='integer' AND output>=0 THEN output END output,
      CASE WHEN typeof(cost) IN ('real','integer') AND cost>=0 THEN CAST(cost AS REAL) END cost
    FROM reports),
  previous AS (
    SELECT *,
      LAG(input) OVER (PARTITION BY session_id, input IS NULL ORDER BY run_id) input_before,
      LAG(cache_read) OVER (PARTITION BY session_id, input IS NULL ORDER BY run_id) cache_before,
      LAG(output) OVER (PARTITION BY session_id, output IS NULL ORDER BY run_id) output_before,
      LAG(cost) OVER (PARTITION BY session_id, cost IS NULL ORDER BY run_id) cost_before
    FROM counts),
  run_usage AS (
    SELECT run_id,
      CASE WHEN backend='codex' AND input_before<=input THEN input-input_before ELSE input END input,
      CASE WHEN backend='codex' AND output_before<=output THEN output-output_before ELSE output END output,
      CASE WHEN backend='claude' AND cost_before<=cost THEN cost-cost_before ELSE cost END cost,
      CASE
        WHEN input IS NULL THEN NULL
        WHEN backend='codex' AND input_before<=input THEN
          CASE WHEN cache_before<=cache_read AND cache_read-cache_before<=input-input_before
            THEN cache_read-cache_before END
        ELSE cache_read
      END cache_read
    FROM previous)";

/// The runs started in the window `?1..=?2` that consumed a scheduled routine's `timer_fired`
/// event in their own project, one row per `(run, routine)`. Follow-ups and other events don't
/// count, so a run that took only those is no routine's.
const ROUTINE_FIRED: &str = "
  fired AS (
    SELECT DISTINCT re.run_id, CAST(json_extract(e.payload,'$.timer_id') AS INTEGER) timer
    FROM run_events re JOIN events e ON e.id=re.event_id JOIN runs r ON r.id=re.run_id
    JOIN lanes l ON l.id=r.lane_id
    WHERE e.source='timer' AND e.kind='timer_fired' AND e.project_id=l.project_id
      AND json_extract(e.payload,'$.category')='schedule'
      AND json_extract(e.payload,'$.timer_id') IS NOT NULL
      AND r.started_at BETWEEN ?1 AND ?2)";

/// The `scope` for [`RUN_USAGE`] in Usage by Routine (#942): only the sessions of the runs in
/// `fired`, once each. `RUN_USAGE` still reads every run of those sessions, inside the window or
/// not, so each run's cumulative baseline is the same as when every session in the window was
/// in scope; sessions with no routine run no longer cost anything.
const ROUTINE_SCOPE: &str =
    "scope AS (SELECT DISTINCT r.session_id FROM fired f JOIN runs r ON r.id=f.run_id)";

fn routine_usage_sql() -> String {
    format!(
        "WITH {ROUTINE_FIRED}, {ROUTINE_SCOPE}, {RUN_USAGE}
        SELECT r.id, p.name,
          (SELECT json_group_array(f.timer) FROM fired f WHERE f.run_id=r.id),
          u.input, u.output, u.cost
        FROM runs r JOIN lanes l ON l.id=r.lane_id JOIN projects p ON p.id=l.project_id
        LEFT JOIN run_usage u ON u.run_id=r.id
        WHERE r.started_at BETWEEN ?1 AND ?2 AND r.id IN (SELECT run_id FROM fired)
        ORDER BY r.id DESC"
    )
}

pub(crate) async fn needs_owner_decision(
    conn: &Connection,
    task: &Task,
    result: &serde_json::Value,
    run: RunId,
    now: Timestamp,
) -> StoreResult<bool> {
    let accepted = query_one(
        conn,
        "SELECT EXISTS(SELECT 1 FROM decisions WHERE task_id=?1 AND tool='workflow_review'
        AND status='answered' AND json_extract(answer,'$.option')=0 AND arguments=?2)",
        params![task.id.get(), json_text(result)?],
        |row| Cols(row).bool(0),
    )
    .await?;
    if accepted {
        return Ok(false);
    }
    let new = NewDecision {
        project_id: task.project_id,
        lane_id: task.lane_id,
        task_id: Some(task.id),
        session_id: None,
        run_id: Some(run),
        tool_call_id: Some("workflow-owner-review".into()),
        tool: "workflow_review".into(),
        arguments: result.clone(),
        arguments_hash: format!("workflow-review:{run}"),
        kind: DecisionKind::Input,
        question: format!("Accept the review for {}?", task.title),
        context: result
            .get("summary")
            .and_then(|v| v.as_str())
            .map(str::to_owned)
            .unwrap_or_else(|| result.to_string()),
        options: ["Accept review", "Request changes"]
            .into_iter()
            .map(|label| DecisionOption {
                label: label.into(),
                effect: json!({"answer":label}),
            })
            .collect(),
        recommended: None,
        offers_standing_rule: false,
        expires_at: None,
        created_at: now,
        urgent: true,
    };
    let (decision, created) = crate::decision::insert_decision_in(conn, None, &new).await?;
    if created {
        crate::decision::enqueue_card(conn, &decision).await?;
    }
    Ok(true)
}

impl HubDb {
    /// Occurrences retain their own run even when the same routine fires again.
    pub async fn routine_history(
        &self,
        timer: Option<TimerId>,
        before: Option<EventId>,
    ) -> StoreResult<Vec<Occurrence>> {
        let sql = "
        SELECT e.id, json_extract(e.payload,'$.timer_id'), p.name,
          json_extract(e.payload,'$.instruction'), COALESCE(json_extract(e.payload,'$.occurrence'),e.received_at),
          r.started_at, COALESCE(json_extract(e.payload,'$.manual'),0),
          CASE WHEN e.status IN ('pending','dead','skipped') THEN e.status ELSE COALESCE(r.status,e.status) END,
          COALESCE(r.error,e.status_reason,
            (SELECT substr(json_extract(o.body,'$.text'),1,4000) FROM outbox o
             WHERE o.run_id=r.id AND o.kind='message' ORDER BY o.id DESC LIMIT 1),r.rationale,r.outcome),
          (SELECT json_group_array(DISTINCT json_extract(c.result,'$.task_id')) FROM tool_calls c
           JOIN run_events re ON re.run_id=c.run_id WHERE re.event_id=e.id AND c.tool='create_task'
             AND json_type(c.result,'$.task_id')='text'),
          (SELECT COUNT(*) FROM run_events inputs WHERE inputs.run_id=r.id)
        FROM events e JOIN projects p ON p.id=e.project_id
        LEFT JOIN runs r ON r.id=(SELECT MAX(re.run_id) FROM run_events re WHERE re.event_id=e.id)
        WHERE e.source='timer' AND e.kind='timer_fired' AND (?1 IS NULL OR json_extract(e.payload,'$.timer_id')=?1)
          AND (?2 IS NULL OR e.id < ?2) ORDER BY e.id DESC LIMIT 50";
        query_all(
            &self.db.reader()?,
            sql,
            params![opt_raw(timer, TimerId::get), opt_raw(before, EventId::get)],
            |row| {
                let c = Cols(row);
                Ok(Occurrence {
                    event: c.id(0)?,
                    timer: c.id(1)?,
                    project: c.text(2)?,
                    instruction: c.text(3)?,
                    due: c.ts(4)?,
                    started: c.opt_ts(5)?,
                    manual: c.bool(6)?,
                    input_count: c.u32(10)?,
                    status: c.text(7)?,
                    result: c.opt_text(8)?,
                    tasks: c
                        .de::<Vec<String>>(9)?
                        .iter()
                        .filter_map(|id| TaskId::parse(id))
                        .collect(),
                })
            },
        )
        .await
    }

    /// A project's run history (#897), newest first, at most `limit` rows: runs that
    /// consumed one of its timer events, its lead's failed or abandoned runs (only when
    /// no `timer` is given), and timer occurrences that started no run. A run that took
    /// events of several routines is one row naming them all in `shared_with` (#905),
    /// and each of those routines' histories finds it. Scoped to
    /// `project` in both queries, so another project's runs never appear.
    pub async fn project_runs(
        &self,
        project: ProjectId,
        timer: Option<TimerId>,
        before: Option<RunCursor>,
        limit: u32,
    ) -> StoreResult<Vec<RoutineRun>> {
        let limit = i64::from(limit.clamp(1, 50));
        let (at, key) = before.map_or((Value::Null, Value::Null), |cursor| {
            (
                Value::Integer(cursor.at.as_millis()),
                Value::Integer(cursor.key),
            )
        });
        let timer = opt_raw(timer, TimerId::get);
        let conn = self.db.reader()?;
        let runs = "
        SELECT r.id, r.lane_id, l.task_id, r.started_at, r.ended_at, r.status, r.outcome,
          r.error, r.rationale, e.id, json_extract(e.payload,'$.timer_id'),
          json_extract(e.payload,'$.instruction'),
          CASE WHEN e.id IS NULL THEN NULL
            ELSE COALESCE(json_extract(e.payload,'$.occurrence'),e.received_at) END,
          COALESCE(json_extract(e.payload,'$.manual'),0), e.status_reason,
          (SELECT substr(json_extract(o.body,'$.text'),1,4000) FROM outbox o
           WHERE o.run_id=r.id AND o.kind='message' ORDER BY o.id DESC LIMIT 1),
          (SELECT json_group_array(DISTINCT json_extract(g.payload,'$.timer_id')) FROM run_events rg
           JOIN events g ON g.id=rg.event_id
           WHERE rg.run_id=r.id AND g.project_id=?1 AND g.source='timer' AND g.kind='timer_fired'
             AND json_extract(g.payload,'$.category')='schedule'),
          r.failure_category, r.retry_safe
        FROM runs r JOIN lanes l ON l.id=r.lane_id
        LEFT JOIN events e ON e.id=(SELECT re.event_id FROM run_events re
          JOIN events f ON f.id=re.event_id
          WHERE re.run_id=r.id AND f.project_id=?1 AND f.source='timer' AND f.kind='timer_fired'
            AND (?2 IS NULL OR json_extract(f.payload,'$.timer_id')=?2)
          ORDER BY CASE WHEN json_extract(f.payload,'$.category')='schedule' THEN 0 ELSE 1 END,
            re.event_id LIMIT 1)
        WHERE l.project_id=?1
          AND (e.id IS NOT NULL
            OR (?2 IS NULL AND l.kind='lead' AND r.status IN ('failed','abandoned')))
          AND (?3 IS NULL OR r.started_at<?3 OR (r.started_at=?3 AND r.id<?4))
        ORDER BY r.started_at DESC, r.id DESC LIMIT ?5";
        let mut rows = query_all(
            &conn,
            runs,
            params![project.get(), timer.clone(), at.clone(), key.clone(), limit],
            |row| {
                let c = Cols(row);
                let started = c.ts(3)?;
                let run: RunId = c.id(0)?;
                let note = c
                    .opt_text(8)?
                    .filter(|text| !text.trim().is_empty())
                    .or(c.opt_text(15)?)
                    .map(|text| text.chars().take(4000).collect());
                let mut routines: Vec<TimerId> = c
                    .opt_de::<Vec<Option<i64>>>(16)?
                    .unwrap_or_default()
                    .into_iter()
                    .flatten()
                    .map(TimerId)
                    .collect();
                routines.sort_unstable();
                routines.dedup();
                if routines.len() < 2 {
                    routines.clear();
                }
                Ok(RoutineRun {
                    position: RunCursor {
                        at: started,
                        key: run.get(),
                    },
                    run: Some(run),
                    lane: c.id(1)?,
                    task: c.opt_id(2)?,
                    timer: c.opt_id(10)?,
                    shared_with: routines,
                    event: c.opt_id(9)?,
                    instruction: c.opt_text(11)?,
                    due: c.opt_ts(12)?,
                    started: Some(started),
                    ended: c.opt_ts(4)?,
                    manual: c.bool(13)?,
                    status: c.text(5)?,
                    outcome: c.opt_text(6)?,
                    failure: crate::failure::stored_or_classified(
                        c.parse(5)?,
                        c.opt_text(7)?.as_deref(),
                        c.opt_text(17)?.as_deref(),
                        c.opt_i64(18)?,
                    ),
                    error: c.opt_text(7)?.or(c.opt_text(14)?),
                    note,
                })
            },
        )
        .await?;
        let idle = "
        SELECT e.id, e.lane_id, l.task_id, json_extract(e.payload,'$.timer_id'),
          json_extract(e.payload,'$.instruction'),
          COALESCE(json_extract(e.payload,'$.occurrence'),e.received_at),
          COALESCE(json_extract(e.payload,'$.manual'),0), e.status, e.status_reason
        FROM events e JOIN lanes l ON l.id=e.lane_id
        WHERE e.project_id=?1 AND e.source='timer' AND e.kind='timer_fired'
          AND (?2 IS NULL OR json_extract(e.payload,'$.timer_id')=?2)
          AND NOT EXISTS (SELECT 1 FROM run_events re WHERE re.event_id=e.id)
          AND (?3 IS NULL
            OR COALESCE(json_extract(e.payload,'$.occurrence'),e.received_at)<?3
            OR (COALESCE(json_extract(e.payload,'$.occurrence'),e.received_at)=?3 AND -e.id<?4))
        ORDER BY COALESCE(json_extract(e.payload,'$.occurrence'),e.received_at) DESC, e.id ASC
        LIMIT ?5";
        rows.extend(
            query_all(
                &conn,
                idle,
                params![project.get(), timer, at, key, limit],
                |row| {
                    let c = Cols(row);
                    let event: EventId = c.id(0)?;
                    let due = c.ts(5)?;
                    Ok(RoutineRun {
                        position: RunCursor {
                            at: due,
                            key: -event.get(),
                        },
                        run: None,
                        lane: c.id(1)?,
                        task: c.opt_id(2)?,
                        timer: c.opt_id(3)?,
                        shared_with: Vec::new(),
                        event: Some(event),
                        instruction: c.opt_text(4)?,
                        due: Some(due),
                        started: None,
                        ended: None,
                        manual: c.bool(6)?,
                        status: c.text(7)?,
                        outcome: None,
                        error: c.opt_text(8)?,
                        failure: None,
                        note: None,
                    })
                },
            )
            .await?,
        );
        rows.sort_by_key(|row| std::cmp::Reverse((row.position.at, row.position.key)));
        rows.truncate(limit as usize);
        Ok(rows)
    }

    /// Input tokens of the last model request in `session`'s latest finished run: how much
    /// its next run rereads. Zero when the backend reports no per-request usage, as Codex.
    pub async fn session_context_tokens(&self, session: SessionId) -> StoreResult<u64> {
        // The last `message` iteration is the context as it now stands; earlier ones were
        // smaller and a `compaction` one is not a request the next run rereads.
        let sql = "SELECT (SELECT COALESCE(json_extract(it.value,'$.input_tokens'),0)
                + COALESCE(json_extract(it.value,'$.cache_read_input_tokens'),0)
                + COALESCE(json_extract(it.value,'$.cache_creation_input_tokens'),0)
              FROM json_each(j.entry,'$.usage.usage.iterations') it
              WHERE COALESCE(json_extract(it.value,'$.type'),'message')='message'
              ORDER BY it.key DESC LIMIT 1)
            FROM journal j JOIN runs r ON r.id=j.run_id
            WHERE r.session_id=?1 AND json_extract(j.entry,'$.type')='finished'
            ORDER BY j.run_id DESC, j.seq DESC LIMIT 1";
        let tokens = query_opt(&self.db.reader()?, sql, params![session.get()], |row| {
            Cols(row).opt_i64(0)
        })
        .await?;
        Ok(tokens.flatten().map_or(0, |n| n.max(0) as u64))
    }

    /// Each finished run's usage in `lane`, counted as `RUN_USAGE` describes for both Task Details
    /// and [`Self::space_usage`].
    pub async fn lane_run_usage(&self, lane: LaneId) -> StoreResult<HashMap<RunId, RunUsage>> {
        let sql = format!(
            "WITH scope AS (SELECT id session_id FROM sessions WHERE lane_id=?1), {RUN_USAGE}
             SELECT run_id,input,output,cost FROM run_usage
             WHERE input IS NOT NULL OR output IS NOT NULL OR cost IS NOT NULL"
        );
        let rows = query_all(&self.db.reader()?, &sql, params![lane.get()], |row| {
            let c = Cols(row);
            let count = |idx| Ok::<_, StoreError>(c.opt_i64(idx)?.map(|n| n as u64));
            Ok((
                c.id(0)?,
                RunUsage {
                    input_tokens: count(1)?,
                    output_tokens: count(2)?,
                    cost_usd: c.opt_real(3)?,
                },
            ))
        })
        .await?;
        Ok(rows.into_iter().collect())
    }

    /// Aggregate each run's usage as `RUN_USAGE` counts it, matching Task Details.
    pub async fn space_usage(
        &self,
        since: Timestamp,
        now: Timestamp,
    ) -> StoreResult<Vec<UsageGroup>> {
        // Earlier runs of a session outside the window still give the baseline for its totals.
        let sql = format!(
            "WITH scope AS (SELECT session_id FROM runs WHERE started_at BETWEEN ?1 AND ?2), {RUN_USAGE},
        samples AS (
          SELECT p.name project, COALESCE(a.name,'Lead') agent, COALESCE(r.backend,'Unknown') backend,
            l.task_id, MAX(0,COALESCE(r.ended_at,?2)-r.started_at) duration, u.input, u.output, u.cost, u.cache_read
          FROM runs r JOIN lanes l ON l.id=r.lane_id JOIN projects p ON p.id=l.project_id
          LEFT JOIN agents a ON a.id=r.agent_id LEFT JOIN run_usage u ON u.run_id=r.id
          WHERE r.started_at BETWEEN ?1 AND ?2)
        SELECT project,agent,backend,COUNT(*),SUM(duration),SUM(COALESCE(input,0)+COALESCE(output,0)),
          COUNT(input+output),CAST(COALESCE(SUM(cost),0) AS REAL),COUNT(cost),
          json_group_array(DISTINCT task_id), COALESCE(SUM(cache_read),0),
          COALESCE(SUM(CASE WHEN cache_read IS NOT NULL THEN input END),0), COUNT(cache_read)
        FROM samples GROUP BY project,agent,backend ORDER BY project,agent,backend"
        );
        query_all(
            &self.db.reader()?,
            &sql,
            params![since.as_millis(), now.as_millis()],
            |row| {
                let c = Cols(row);
                let cache_reports = c.i64(12)? as u64;
                let cache = if cache_reports == 0 {
                    None
                } else {
                    Some(CacheUsage {
                        read_tokens: c.i64(10)? as u64,
                        input_tokens: c.i64(11)? as u64,
                        reports: cache_reports,
                    })
                };
                Ok(UsageGroup {
                    project: c.text(0)?,
                    agent: c.text(1)?,
                    backend: c.text(2)?,
                    runs: c.i64(3)? as u64,
                    duration_ms: c.i64(4)? as u64,
                    tokens: c.i64(5)? as u64,
                    token_reports: c.i64(6)? as u64,
                    cost: c.real(7)?,
                    cost_reports: c.i64(8)? as u64,
                    cache,
                    tasks: c
                        .de::<Vec<Option<TaskId>>>(9)?
                        .into_iter()
                        .flatten()
                        .collect(),
                })
            },
        )
        .await
    }

    /// Usage by routine for runs started in the window (#909), counted as
    /// [`Self::space_usage`] counts it. A run belongs to the set of the
    /// project's routines whose `timer_fired` events it consumed: one routine,
    /// or a shared bucket when it took several routines' events at once, so
    /// a run is counted once. Runs that consumed no routine event are left
    /// out. Busiest first.
    pub async fn routine_usage(
        &self,
        since: Timestamp,
        now: Timestamp,
    ) -> StoreResult<Vec<RoutineUsage>> {
        self.routine_usage_from(&routine_usage_sql(), since, now)
            .await
    }

    /// [`Self::routine_usage`] over `sql`, which returns `(run, project, timers JSON, input,
    /// output, cost)` for the window `?1..=?2`. Tests pass the earlier query to compare.
    async fn routine_usage_from(
        &self,
        sql: &str,
        since: Timestamp,
        now: Timestamp,
    ) -> StoreResult<Vec<RoutineUsage>> {
        let conn = self.db.reader()?;
        let runs = query_all(
            &conn,
            sql,
            params![since.as_millis(), now.as_millis()],
            |row| {
                let c = Cols(row);
                let mut timers: Vec<TimerId> = c.de(2)?;
                timers.sort();
                timers.dedup();
                let tokens = match (c.opt_i64(3)?, c.opt_i64(4)?) {
                    (Some(input), Some(output)) => Some((input.max(0) + output.max(0)) as u64),
                    _ => None,
                };
                Ok((
                    c.id::<RunId>(0)?,
                    c.text(1)?,
                    timers,
                    tokens,
                    c.opt_real(5)?,
                ))
            },
        )
        .await?;
        let instructions: HashMap<TimerId, String> = query_all(
            &conn,
            "SELECT id, instruction FROM timers WHERE category = 'schedule'",
            Vec::<Value>::new(),
            |row| {
                let c = Cols(row);
                Ok((c.id(0)?, c.text(1)?))
            },
        )
        .await?
        .into_iter()
        .collect();
        let mut buckets: Vec<(RoutineUsage, Vec<u64>)> = Vec::new();
        for (run, project, routines, tokens, cost) in runs {
            let at = match buckets
                .iter()
                .position(|(b, _)| b.project == project && b.routines == routines)
            {
                Some(at) => at,
                None => {
                    let instruction = match routines.as_slice() {
                        [one] => instructions.get(one).cloned(),
                        _ => None,
                    };
                    buckets.push((
                        RoutineUsage {
                            project,
                            routines,
                            instruction,
                            runs: 0,
                            tokens: 0,
                            token_reports: 0,
                            median_tokens: None,
                            cost: 0.0,
                            cost_reports: 0,
                            run_ids: Vec::new(),
                        },
                        Vec::new(),
                    ));
                    buckets.len() - 1
                }
            };
            let (bucket, reported) = &mut buckets[at];
            bucket.runs += 1;
            bucket.run_ids.push(run);
            if let Some(tokens) = tokens {
                bucket.tokens += tokens;
                bucket.token_reports += 1;
                reported.push(tokens);
            }
            if let Some(cost) = cost {
                bucket.cost += cost;
                bucket.cost_reports += 1;
            }
        }
        let mut usage: Vec<RoutineUsage> = buckets
            .into_iter()
            .map(|(mut bucket, mut reported)| {
                reported.sort_unstable();
                bucket.median_tokens = median(&reported);
                bucket
            })
            .collect();
        usage.sort_by(|a, b| {
            b.tokens
                .cmp(&a.tokens)
                .then(b.runs.cmp(&a.runs))
                .then_with(|| (&a.project, &a.routines).cmp(&(&b.project, &b.routines)))
        });
        Ok(usage)
    }

    /// Search published records without reading worktree paths or returning image bytes.
    pub async fn project_outputs(
        &self,
        project: ProjectId,
        search: &str,
    ) -> StoreResult<Vec<ProjectOutput>> {
        let prefix = format!("projects/{}/", project.get());
        let sql = "
        SELECT kind,name,at,task_id,run_id,target,event_id,image_index FROM (
          SELECT 'pr' kind, json_extract(d.outcome,'$.pull_request') target,
            COALESCE(t.title,'Pull request') name,d.created_at at,d.task_id,d.run_id,NULL event_id,NULL image_index
          FROM decisions d LEFT JOIN tasks t ON t.id=d.task_id WHERE d.project_id=?1
            AND d.tool IN ('publish_branch','open_pull_request') AND json_extract(d.outcome,'$.performed')=1
            AND json_type(d.outcome,'$.pull_request')='text'
          UNION ALL
          SELECT 'report','project/'||substr(m.path,length(?2)+1),substr(m.path,length(?2)+15),
            m.written_at,l.task_id,m.written_by_run,NULL,NULL
          FROM memory_files m LEFT JOIN runs r ON r.id=m.written_by_run LEFT JOIN lanes l ON l.id=r.lane_id
          WHERE m.deleted=0 AND m.path LIKE ?2||'notes/reports/%' AND m.path NOT LIKE '%/INDEX.md'
          UNION ALL
          SELECT 'image','',json_extract(i.value,'$.name'),e.received_at,l.task_id,NULL,e.id,CAST(i.key AS INTEGER)
          FROM events e JOIN lanes l ON l.id=e.lane_id JOIN json_each(e.payload,'$.images') i
          WHERE e.project_id=?1 AND e.kind='user_message'
        ) WHERE instr(lower(name||' '||target),lower(?3))>0 ORDER BY at DESC,kind,name LIMIT 100";
        query_all(
            &self.db.reader()?,
            sql,
            params![project.get(), prefix, search],
            |row| {
                let c = Cols(row);
                let source = match c.text(0)?.as_str() {
                    "pr" => OutputSource::PullRequest(c.text(5)?),
                    "report" => OutputSource::Report(c.text(5)?),
                    _ => OutputSource::Attachment {
                        event: c.id(6)?,
                        index: c.u32(7)?,
                    },
                };
                Ok(ProjectOutput {
                    name: c.text(1)?,
                    at: c.ts(2)?,
                    source,
                    task: c.opt_id(3)?,
                    run: c.opt_id(4)?,
                })
            },
        )
        .await
    }

    /// The reports `task` published and the pull requests it opened or
    /// pushed to, in `project`, newest first, `limit` at most (#939).
    ///
    /// Scoped to the project and the exact task before the limit, and each
    /// pull request URL counts once (its newest publication), so repeated
    /// pushes never crowd out other outputs. A report is the task's when one
    /// of its runs created it (`published_by_task`), whoever edited it since;
    /// it is listed under its current path while it is live.
    pub async fn task_outputs(
        &self,
        project: ProjectId,
        task: TaskId,
        limit: u32,
    ) -> StoreResult<Vec<ProjectOutput>> {
        let prefix = format!("projects/{}/", project.get());
        let sql = "
        SELECT kind,name,at,run_id,target FROM (
          SELECT 'pr' kind,p.url name,p.at,NULL run_id,p.url target FROM (
            SELECT json_extract(d.outcome,'$.pull_request') url,MAX(d.created_at) at
            FROM decisions d WHERE d.project_id=?1 AND d.task_id=?2
              AND d.tool IN ('publish_branch','open_pull_request')
              AND json_extract(d.outcome,'$.performed')=1
              AND json_type(d.outcome,'$.pull_request')='text'
            GROUP BY url) p
          UNION ALL
          SELECT 'report',substr(m.path,length(?3)+15),m.written_at,m.written_by_run,
            'project/'||substr(m.path,length(?3)+1)
          FROM memory_files m
          WHERE m.deleted=0 AND m.published_by_task=?2
            AND substr(m.path,1,length(?3)+14)=?3||'notes/reports/'
            AND m.path NOT LIKE '%/INDEX.md'
        ) ORDER BY at DESC,kind,target LIMIT ?4";
        query_all(
            &self.db.reader()?,
            sql,
            params![project.get(), task.get(), prefix, i64::from(limit)],
            |row| {
                let c = Cols(row);
                let source = match c.text(0)?.as_str() {
                    "pr" => OutputSource::PullRequest(c.text(4)?),
                    _ => OutputSource::Report(c.text(4)?),
                };
                Ok(ProjectOutput {
                    name: c.text(1)?,
                    at: c.ts(2)?,
                    source,
                    task: Some(task),
                    run: c.opt_id(3)?,
                })
            },
        )
        .await
    }

    /// Fetch one selected attachment in its originating project.
    pub async fn output_image(
        &self,
        project: ProjectId,
        event: EventId,
        index: u32,
    ) -> StoreResult<Option<ImageAttachment>> {
        query_opt(
            &self.db.reader()?,
            "SELECT i.value FROM events e JOIN json_each(e.payload,'$.images') i
        WHERE e.project_id=?1 AND e.id=?2 AND e.kind='user_message' AND i.key=?3",
            params![project.get(), event.get(), i64::from(index)],
            |row| Cols(row).de(0),
        )
        .await
    }
}

/// The median of sorted counts: the mean of the middle two, rounded down,
/// for an even number. `None` for none.
fn median(sorted: &[u64]) -> Option<u64> {
    let n = sorted.len();
    match n {
        0 => None,
        _ if n % 2 == 1 => Some(sorted[n / 2]),
        _ => Some((sorted[n / 2 - 1] + sorted[n / 2]) / 2),
    }
}
