# Workflow execution roadmap

**Approved direction; implementation is staged.** Baseline: `d344611f`.
Track the implementation in [issue #1364](https://github.com/wheregmis/threadlane/issues/1364).
This plan changes no live board, worker, permission, routine or approval.
The goal is a software factory that reliably carries a goal from intake to
verified work and an independent review, while asking its owner only for
actual decisions. Keep the local hub and existing workers; do not build a
second scheduler.

## Baseline and gap

| Implemented today | What this roadmap adds |
| --- | --- |
| [Version 1 workflows](README.md#reusable-software-workflows) snapshot a template, goal, ordered dependent tasks and reviewer. Create is inert; stages advance by explicit start/review. | Durable stage attempts, verified input/output records, bounded automatic progression, and eventually a real dependency graph. |
| [`handoff.blood`](handoff.blood) binds a routine to a workflow with explicit owner approval, revision/issue identity, deduplication and receipt. | Keep this intake gate; do not mistake intake for a successful workflow run or replay old findings. |
| [`task_result.blood`](task_result.blood) distinguishes complete, partial and blocked objectives and has bounded continuation. [`task_review.blood`](task_review.blood) checks independent review provenance. | Bind these results and exact checkout evidence to each workflow attempt, including read-only verification; reject stale upstream results. |
| [`workflows.blood`](workflows.blood) re-reads board state, routes named roles, and checks dependency placement. [`workflow_view.blood`](workflow_view.blood) renders a vertical timeline. | Recover stage claims after restart; support true event waits, fan-out/fan-in and a live graph showing why each stage is blocked. |

## Delivery sequence

Land each item independently, with tests, before enabling the next. The
checkboxes track **planned** work, not completed implementation. A stage
ending successfully is not proof that its goal, checks or review succeeded.

### 0. Review correctness before automation

- [ ] Audit all workflow review and rerun paths. Close any stale or unsafe
  transitions before enabling automation: a superseded author result,
  changed input/head/base, missing evidence, partial output, stopped run,
  guest or revoked worker, or non-independent reviewer cannot satisfy the
  gate. Use the existing exact reviewer proof and current project policy;
  never infer approval from prose, exit status or a report.
- [ ] Add regressions for author reruns, stale review receipts, reviewer
  identity/placement changes, unverified PR status and absent checkout
  evidence. Downstream work waits or is explicitly invalidated; unrelated
  work and existing approval/revocation behavior stay unchanged.

### 1. Durable workflow runs and stage receipts

- [ ] Add a versioned execution record to the existing SQLite board.
  Distinguish immutable template revision, workflow instance, stable stage
  ID, attempt and producer run. Record state, claim/settle timestamps,
  decision/authorization reference, and bounded failure reason. Retain
  attempt history; do not infer a receipt from existing `Done` tasks.
- [ ] At dispatch, pin the exact consumed input: project/repository and
  attached checkout, dependency attempt/run, commit/tree/base and worktree
  provenance. At completion, record worker-verified output commit/tree or
  **no change** with the consumed SHA still verified. A Reporter/Verifier
  that makes no commit is successful only if it checked the exact input and
  produced required check evidence. Record command, exit status, platform,
  evidence reference/hash and remaining acceptance items; agent text is
  contextual, not proof. Keep evidence out of compiler caches and redact
  secrets from receipts.
- [ ] Commit the stage transition and its idempotency key/dispatch intent
  together. Only one live claim for an eligible attempt; compare the pinned
  generation, dependencies and current state before launch. Consume
  completion events once per attempt, and replay/reconcile unfinished
  intent and worker state on hub restart. Do not put network calls in the
  transaction or dispatch a duplicate when the prior outcome is uncertain.
- [ ] Tests: duplicate claims and duplicate/out-of-order completion events;
  crash before and after the claim/settle commit; no-change verification;
  predecessor rerun after downstream reservation; wrong checkout/commit;
  missing or failed evidence; old manual workflows remain readable.

**Protocol 50 provenance slice (P1).** Fresh ordinary stages on one owned
Git station bind the canonical workflow definition, role/provider/model,
worker mapping, exact job and preceding commit to a durable input record in
the board's existing options table. The worker reports its verified clean
start/end commits and checkout identity; a no-change stage must preserve
the exact preceding commit. The hub accepts a receipt only for the current
claimed run and a valid complete task-outcome block with nonempty checks.
A partial, blocker, stop/defer, missing receipt or provider error cannot
advance or trigger a review. Existing unverified runs remain historical;
a workflow enrolled in exact receipts cannot fall back to an older
unverified author.

These structured check descriptions are **agent-reported evidence**, not
machine-attested command/exit results. They do not independently establish
that a test passed. Owners still inspect evidence and start stages manually.
An exact code review from before a no-change verification is identified as
such, never a fresh post-check verdict. Host-owned command/exit evidence,
fresh workflow-final review policy, cross-machine published input support,
automatic transitions, and exact interrupted-stage resume/retry remain
separate follow-ups. In this slice, failed/stale attempts and structured
requests for external actions stop with an explicit reason; a fresh stage
or separately authorized ordinary task is required. No approval is granted
by a stage receipt.

**Host-check groundwork (P1.2, held/private).** One typed synthetic
owner attempt binds the exact current workflow receipt, source checkout and
station mapping, commit/tree, source/admin snapshot, fixed Linux tool and
reader profile, expiry and budget. A board-wide exclusive claim allocates
one nonce; the first start is durably marked before send, and a reconnect
polls the same request. A lost/unknown reply or timeout cannot clear its
slot or allocate a new attempt. Cancellation before send releases safely;
after send it must be reconciled against verified whole-job quiescence.
Generic relay v51 denies verifier frames statelessly before any journal
write; a dedicated authenticated, host-key-pinned enrolled SSH route is a
separate prerequisite. Cloud and legacy/mounted fallback remain unavailable.

The held native fixtures use only a disposable station and synthetic owner
gesture. They connect a confined Git reader and fresh exact snapshots to
fixed Linux Blood 0.0.28 check/lint/native-test commands, not agent-supplied
argv. The root selector admits a single package or a canonical workspace
manifest; a literal member selector is distinct and never claims whole-workspace
coverage. The trusted station supervisor freezes exact source evidence before
and after; observed command status/counts/hashes are stored on the same
attempt row, not as a workflow approval. Local command-parser/sandbox
fixtures remain observations only. Native test code can potentially distort
its own report/cache; even an observed exit zero is **not** attested command
coverage, a passed check gate, review approval or automatic advancement.
An exact quiescent observed terminal can be acknowledged in the private
fixture: a durable tombstone precedes removal of the known command snapshots;
corrupt, unacknowledged or unknown journals block new station attempts. The
held spool retains up to 128 attempt tombstones and refuses rather than reuses
a spent nonce. Schema 44 stores the one owner-confirmed attempt and its exact terminal/ACK;
no historical approval is inferred on migration. The native local Workflows
window can prepare a read-only exact preview from an enrolled SSH station,
then explicitly confirm one fixed recipe. Linked/phone/CLI/generic actions
cannot allocate owner approval. Background native hub sync reconciles the
exact request and ACK before another claim. The separate enrolled SSH supervisor route requires a
protected explicit station provision, exact worker build, and durable
request/hashed single-use random child capability. It does not load agent
setups. Its async poll/cancel/ack contract keeps an abandoned claim unknown;
only a quiescent actual supervisor terminal may be reconciled. The native window owns its nonserialized preview and shows source, station,
scope, command observations and cancellation/unknown without altering the
normal review action. No new action grant or automatic verdict.

The practical initial trust model is a trusted Mac hub and explicitly
enrolled Linux station with a trusted supervisory UID, protected provisioned
native reader/compiler profile and isolated job processes. It is not a
defense against a malicious unconfined process sharing that UID. Before live activation, explicitly provision and verify the enrolled
station/hub with protected tool pins and test actual owner action and strict
SSH; source-only native owner opt-in and dedicated ingress are not a live
installation. Preserve bounded durable claim
and tombstone retention, cancellation/timeout/whole-job quiescence and
recovery across restart. No blind process kills or automatic replay after
lost evidence. Per-process/time/output limits are not adversarial aggregate
CPU/disk quotas. RLIMIT_NPROC is charged against the applicable real UID
/thread count, not one job; before automatic retry or advance, test actual
user mapping and normal/busy-worker coexistence on bounded disposable
fixtures. Distinguish fork/resource pressure from source failure. Preserve existing independent review and scoped action
permissions; any automatic transition needs separately authenticated
complete check and review evidence.

### 2. Bounded automatic progression and repair

- [ ] Add an explicit, owner-selected auto-advance mode to a workflow
  instance. Manual remains the default, saved templates remain inert,
  and current routine binding approvals stay separate. Reuse the existing
  scheduler and approval boundary for every eligible stage and reviewer.
- [ ] Declare allowed typed transitions: successful verified result can
  advance; partial or blocker parks; failed check or independent changes
  requested can return to a declared repair stage. Each repair has a
  bounded attempt budget, exact new output pin and fresh independent
  verification/review. Unknown outcome, ambiguous evidence or exhausted
  budget stops with a useful reason. A stage or agent cannot invent a new
  transition by writing a `next` label in its answer.
- [ ] Provide pause/resume, cancel and retry at the instance/attempt level.
  Resume revalidates current role, provider, machine, project policy and
  exact inputs; no stale receipt or changed approval becomes active again.
  This feature grants no new authority to push, merge, publish, release
  or change permissions. Existing scoped grants and explicit owner gates
  remain enforced by the normal action path; a workflow transition is not
  approval. No loop reduces review requirements.
- [ ] Tests: creation and preview start zero agents; authorized start
  advances once; partial/failed/unknown/stale result never advances;
  repair limit and re-review; manual/paused/archived/revoked mode unchanged;
  restart and repeated owner actions cannot duplicate an attempt.

### 3. Event waits, retries and eligible fallback

- [ ] Persist typed wait reasons: actual owner decision, worker capacity,
  external check/event, or transient retry. Park without holding an agent
  slot. Human waits resume only from a current authorized answer or an
  actual event settling the question. Use host-owned read-only adapters for
  CI/PR/release evidence, not model-supplied shell commands. Capture the
  initial observation at park time so completion between park and first
  poll is not lost. Reconcile after reconnect and retain polling fallback;
  follow the notification-hint and transactional-receipt direction in
  [decision wakes](decision-wakes.md).
- [ ] Back off transient failures with jitter, cap retry/wake attempts and
  stop repeated unchanged waits. Capacity waits do not burn retry budget.
  Use the existing eligible account, role, provider and machine fallback
  only if it preserves the required checkout and evidence; otherwise
  report the blocker. Respect cooldowns, budgets, host capabilities and
  guest/owner boundaries. Group duplicate routine/PR waits and obsolete
  cards; never consume an unanswered owner decision as a retry.
- [ ] Tests: event just before/after park, duplicate/lost/delayed event,
  disconnect/restart, CI becomes terminal, quota/capacity recovery, unsafe
  fallback refused, repeated unchanged wait parks, settled question retires
  without inventing approval, one actionable card for the same blocker.

### 4. DAG fan-out and evidence-backed joins

- [ ] Version the graph definition; edges identify required output and
  transition conditions. Reject cycles except the explicit bounded repair
  transitions from step 2. Parallel eligible stages can share the same
  immutable input, but each writer gets an isolated worktree and branch.
  Preserve a successful sibling's receipt when another fails; retry only
  what remains current and unfinished.
- [ ] A join declares its required predecessors. Read-only fan-in accepts
  only complete evidence for the same pinned input. Work-producing fan-in
  creates an isolated, deterministic integration candidate from the exact
  predecessor commits; detect conflicts or missing objects and stop rather
  than choosing silently. Verify the joined tree before review. A join is
  not permission to merge or push a remote branch.
- [ ] Tests: fan-out capacity; one sibling succeeds and one fails; retry and
  restart do not rerun the successful sibling; missing/stale/conflicting
  outputs block the join; exact successful join tree is reviewed, changed
  join invalidates prior evidence; parallel projects cannot cross-consume
  receipts.

### 5. Visual workflow editor, live execution graph and presets

- [ ] Replace the current ordered-stage editor with an actual graph editor
  over the versioned definition, not a separate display-only canvas.
  Show stage type, dependencies, actor eligibility and validation; preview
  never enqueues. Preserve the compact timeline/list as an accessible
  fallback. The live graph shows exact attempts, current blockers, retry
  timing, evidence and owner questions, with drill-through to task and diff.
- [ ] Ship versioned built-in templates: feature (build → verify → independent
  review → owner shipping decision); bug (reproduce → fix → verify → review);
  review-only (exact PR/read-only review, findings or verdict); upkeep
  (verified routine intake → scoped task → verification → review). Reuse
  existing controls for publication, scheduling and project setup. Expose
  bounded repair edges explicitly; never start a template merely by saving.
- [ ] Tests: illegal edges/loops rejected; no runs on preview/create;
  editing a template creates a new revision and never changes in-flight
  definition; graph and timeline match persisted state after reconnect;
  narrow/mobile, keyboard and accessibility checks; all four presets
  execute in isolated fixtures with blocked, repair and successful paths.

## Acceptance and rollout

Measure before changing behavior, then compare on the same disposable
fixtures and explicitly approved dogfood runs. No performance baseline is
claimed here. Instrument existing events (not agent polling):

| Metric | Acceptance |
| --- | --- |
| Eligible-to-claimed queue wait and stage start-to-settle time (p50/p95), by worker and reason | Establish and compare a baseline; event-ready stages start promptly within capacity. Distinguish blocked time from agent execution. |
| Duplicate claims, stage executions and consumed decision/event receipts after replay | Zero duplicate *local* claims/consumption in the crash/replay fixtures. Reconcile ambiguous remote effects before retry; do not promise exactly-once provider/GitHub side effects. |
| Completed siblings redone after another stage fails | Zero, unless their pinned input became stale and an explicit fresh attempt is required. |
| Owner cards and time waiting on owner | Measure which cards require an actual decision; internal handoffs, capacity, transient errors and already-settled questions do not generate duplicate owner questions. Preserve every genuinely required approval. |
| Evidence and review coverage | Every automatic advancement/join has a current verified input/output receipt and gate; missing evidence stops, not passes. |

- Use additive schema changes at the next free migration and verify old
  boards on copies; no retroactive automatic mode or inferred receipts.
  Legacy v1 remains manual and readable. New definitions are pinned per
  instance. Keep rollback/restore and existing history available; old
  clients must refuse unsupported execution versions, not silently run them.
- Validate with the repository-pinned Blood toolchain, bounded cache and
  disposable HOME/board/spaces. Test restart/replay and affected worker
  paths on matching Mac/Linux; no live board changes in development tests.
  Installing the already staged protocol-49 relay/phone pair is a
  **separate rollout workstream**. A future phase-1 source change may
  deliberately require protocol 50 for exact stage evidence; if so, test
  coordinated hub, worker and phone compatibility, including rejection of
  incompatible peers and a documented upgrade path. Merging source and
  validating compatibility do not authorize installation or activation;
  obtain explicit install approval separately.
- Roll out behind the explicit per-instance opt-in only after the receipt
  and review correctness prerequisites pass independent review. Keep
  manual start, normal owner permissions, stop controls and capacity
  controls intact. Compare metrics before widening any rollout. Release and
  installation are separate decisions; this document is not an authorization
  to alter a user's installed board.

## Source patterns, not dependencies

These are implemented or documented mechanisms observed in public primary
sources. They are useful design references, not claims of equivalent
Threadlane capability, and no external code or runtime is being imported.

- [OpenFactory flow implementation, `b095c071`](https://github.com/AgentlyLabs/OpenFactory/blob/b095c071853f9243e12522aeea59c9319e8de96d/src/flow.mjs)
  and [run guide](https://github.com/AgentlyLabs/OpenFactory/blob/b095c071853f9243e12522aeea59c9319e8de96d/docs/run.md): committed workflow definitions, allowed transitions, fresh-role handovers,
  human-step records and capped repetitions. Its guide acknowledges limited
  shell enforcement. Use Threadlane's host-side gates and exact evidence,
  not prompt-only permission controls.
- [Noop waits, `03047dcd`](https://github.com/huacnlee/noop/blob/03047dcd19ac0cd029234380064183be8319faa1/backend/src/waits.ts),
  [daemon](https://github.com/huacnlee/noop/blob/03047dcd19ac0cd029234380064183be8319faa1/backend/src/cli.ts)
  and [supervisor](https://github.com/huacnlee/noop/blob/03047dcd19ac0cd029234380064183be8319faa1/backend/src/supervisor.ts): human/machine/event parking, baseline observation, bounded wake
  backoff, parent consolidation, and stale-card reconciliation. Avoid its
  arbitrary agent-provided shell probes and any inference that a closed PR
  or terminal child means verified success.
- [Symphony specification](https://github.com/openai/symphony/blob/main/SPEC.md)
  and [Elixir orchestrator](https://github.com/openai/symphony/blob/main/elixir/lib/symphony_elixir/orchestrator.ex): one scheduling authority, deterministic issue workspaces, reconcile before
  dispatch, capped retries. Its specification explicitly does not restore
  exact in-memory scheduler state; Threadlane's SQLite receipts should.
- [LangGraph persistence](https://docs.langchain.com/oss/python/langgraph/persistence)
  and [actual execution loop](https://github.com/langchain-ai/langgraph/blob/main/libs/langgraph/langgraph/pregel/_loop.py): per-task pending writes preserve successful sibling outputs before a join.
  This is a generic graph runtime, not a software-factory product; use the
  checkpoint concept, not a new framework or a promise of exactly-once effects.
