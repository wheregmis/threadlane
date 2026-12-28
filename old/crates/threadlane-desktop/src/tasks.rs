//! Tasks as the project board and the task screen show them (Plan.md §5.2,
//! §11.1).

use serde_json::Value as Json;
use threadlane_core::client::{ConversationEntry, RunStep, TaskDetail, TaskSummary};
use threadlane_core::ids::{DecisionId, TaskId};
use threadlane_core::link::MERGE_CHECKS;
use threadlane_core::model::{
    DecisionKind, DecisionStatus, FailureCategory, RunOutcome, RunStatus, Task, TaskOrigin,
    TaskStatus,
};
use threadlane_core::time::Timestamp;
use threadlane_core::workspace::{DiffPreview, MergeCheck};

use crate::{AppState, Destination, When, count_form, duration, format_count, proposed_assignee};

/// The start of a `waiting_reason` that says no model account is free
/// (`threadlane-store`'s `BLOCKED_REASON`, Plan.md §5.3).
const BLOCKED: &str = "blocked";

/// The `error` of a run that stopped at its account's usage limit
/// (`threadlane-store`'s `USAGE_LIMIT_ERROR`, Plan.md §5.3).
const USAGE_LIMIT_STOP: &str = "the account reached its usage limit";

/// One column of the board.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Column {
    /// `Queued`, `Running`, `Waiting on you`, ...
    pub title: &'static str,
    /// Its visible tasks, oldest first except for Done.
    pub cards: Vec<BoardCard>,
    /// The total shown in the column heading, including any collapsed tasks.
    pub count: usize,
    /// The count label for hidden Done cards, if any.
    pub more: Option<String>,
    /// Open proposals that have yet to create a task.
    pub proposals: Vec<ProposalCard>,
}

/// One task on the board.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoardCard {
    /// Its id.
    pub id: TaskId,
    /// What to do.
    pub title: String,
    /// `Engineer · macbook · 12 min`: its agent, and its machine or why it
    /// is not running.
    pub meta: String,
    /// How long the task has been running or queued.
    pub elapsed: Option<String>,
    /// Whether this task still accepts cancellation.
    pub can_cancel: bool,
    /// Whether this task failed and can be retried.
    pub can_retry: bool,
    /// The decision waiting on you in it, which the card offers to answer.
    pub decision: Option<DecisionId>,
    /// That decision's options, which answer it from the card.
    pub options: Vec<String>,
    /// Whether its branch merges into its base, from [`merge_state`].
    pub merge: Option<String>,
    /// Active space skill playbook slugs on this task.
    pub playbooks: Vec<String>,
    /// The agent doing it, for its badge.
    pub agent: String,
    /// What its active run did last, while it runs.
    pub step: Option<String>,
    /// Its pull request, which the card offers to open for review.
    pub review: Option<String>,
    /// The other agents a queued task can go to instead.
    pub reassign: Vec<String>,
}

/// The hub change a card dropped on another board column stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoardMove {
    /// Dropped where it was.
    Stay,
    /// Cancel it, once you confirm.
    Cancel,
    /// Queue the failed task again.
    Retry,
}

/// What dropping a card from column `from` on column `to` asks the hub to
/// do. Only Cancel and Retry are status changes you can make: the hub moves
/// a task through the other columns itself.
///
/// # Errors
///
/// Why the hub has no such change, in a sentence.
pub fn board_move(from: &str, to: &str) -> Result<BoardMove, String> {
    match (from, to) {
        _ if from == to => Ok(BoardMove::Stay),
        ("Failed", "Queued") => Ok(BoardMove::Retry),
        ("Done" | "Failed" | "Cancelled", _) => Err(format!(
            "A {} task has ended; only a failed one can go back to Queued.",
            from.to_lowercase()
        )),
        (_, "Cancelled") => Ok(BoardMove::Cancel),
        _ => Err(format!(
            "Tasks can't be moved to {to}: the hub moves them there as the work goes. Drop on Cancelled to cancel one."
        )),
    }
}

/// An open proposal on the board with the two in-place answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProposalCard {
    /// The decision to answer.
    pub id: DecisionId,
    /// The proposed task's title.
    pub title: String,
    /// The proposing agent and the assignee.
    pub meta: String,
    /// The option that starts the task.
    pub start: Option<String>,
    /// The option that declines this proposal once.
    pub decline: Option<String>,
}

/// How many of the most recently finished tasks the board shows.
const DONE_SHOWN: usize = 5;

/// How many failed tasks the Inbox lists.
const FAILED_SHOWN: usize = 5;

/// How many days back the Inbox lists failed tasks.
const FAILED_DAYS: u64 = 7;

/// The columns in board order, and whether each is shown when empty.
const COLUMNS: [(&str, bool); 10] = [
    ("Proposed", false),
    ("Queued", true),
    ("Blocked", false),
    ("Running", true),
    ("In review", false),
    ("Sleeping", false),
    ("Waiting on you", true),
    ("Done", true),
    ("Failed", false),
    ("Cancelled", false),
];

fn column_of(status: TaskStatus, waiting_reason: Option<&str>) -> &'static str {
    match status {
        TaskStatus::Proposed => "Proposed",
        TaskStatus::Queued if waiting_reason.is_some_and(|why| why.starts_with(BLOCKED)) => {
            "Blocked"
        }
        TaskStatus::Queued => "Queued",
        TaskStatus::Running => "Running",
        TaskStatus::InReview => "In review",
        TaskStatus::Sleeping => "Sleeping",
        TaskStatus::WaitingOnYou => "Waiting on you",
        TaskStatus::Done => "Done",
        TaskStatus::Failed => "Failed",
        TaskStatus::Cancelled => "Cancelled",
    }
}

/// The triage groups on the space-wide Tasks screen, in priority order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TaskGroup {
    NeedsYou,
    Failed,
    Running,
    Queued,
    Done,
    /// Finished tasks that were archived: off the board, still findable.
    Archived,
}

impl TaskGroup {
    /// All groups in triage order.
    pub const ALL: [Self; 6] = [
        Self::NeedsYou,
        Self::Failed,
        Self::Running,
        Self::Queued,
        Self::Done,
        Self::Archived,
    ];

    /// Section / chip label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::NeedsYou => "Needs you",
            Self::Failed => "Failed",
            Self::Running => "Running",
            Self::Queued => "Queued",
            Self::Done => "Done",
            Self::Archived => "Archived",
        }
    }

    /// The triage group of a task: archived ones in their own group.
    #[must_use]
    pub fn of_task(task: &Task) -> Self {
        if task.is_archived() {
            Self::Archived
        } else {
            Self::of(task.status)
        }
    }

    /// Maps a task status to its triage group.
    #[must_use]
    pub const fn of(status: TaskStatus) -> Self {
        match status {
            TaskStatus::WaitingOnYou | TaskStatus::Proposed => Self::NeedsYou,
            TaskStatus::Failed => Self::Failed,
            TaskStatus::Running | TaskStatus::InReview => Self::Running,
            TaskStatus::Queued | TaskStatus::Sleeping => Self::Queued,
            TaskStatus::Done | TaskStatus::Cancelled => Self::Done,
        }
    }
}

/// Active filters on the space-wide Tasks triage view.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SpaceTaskFilter {
    /// Optional status group filter.
    pub status: Option<TaskGroup>,
    /// Optional project name filter.
    pub project: Option<String>,
    /// Optional agent name filter.
    pub agent: Option<String>,
}

impl SpaceTaskFilter {
    /// Whether any filter is currently active.
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.status.is_some() || self.project.is_some() || self.agent.is_some()
    }
}

/// One row in a triage section of the space-wide Tasks screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskTriageRow {
    pub id: TaskId,
    pub title: String,
    pub project: String,
    pub agent: String,
    pub status: &'static str,
    pub group: TaskGroup,
    /// Elapsed time (for active/queued) or completion/creation moment (for done/failed).
    pub time: String,
    /// Whether to dim the row and omit the status pill (ordinary Done rows).
    pub quiet: bool,
}

/// One grouped section of the space-wide Tasks screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskTriageSection {
    pub group: TaskGroup,
    pub total: usize,
    pub collapsed: bool,
    pub rows: Vec<TaskTriageRow>,
}

/// Everything the space-wide Tasks triage screen renders.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SpaceTasksView {
    pub total: usize,
    pub matched: usize,
    pub projects: Vec<String>,
    pub agents: Vec<String>,
    pub group_counts: Vec<(TaskGroup, usize)>,
    pub sections: Vec<TaskTriageSection>,
}

/// A project header's tally of its tasks: "2 running · 1 needs you · 3 done".
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WorkCounts {
    pub running: usize,
    /// Tasks an agent is checking or reviewing before they finish. Agents
    /// do that work, so it is not counted as needing you.
    pub in_review: usize,
    /// Tasks that stay put until you act: ones waiting on your decision,
    /// and proposals waiting for you to accept or decline them. The same
    /// tasks the board's Waiting on you and Proposed columns hold.
    pub needs_you: usize,
    pub failed: usize,
    pub done: usize,
}

/// Count `tasks` the way a project header shows them. "Needs you" holds
/// only tasks that wait on you, not every status the board tints amber.
#[must_use]
pub fn work_counts(tasks: &[TaskSummary]) -> WorkCounts {
    let mut counts = WorkCounts::default();
    for summary in tasks {
        let slot = match summary.task.status {
            TaskStatus::Running => &mut counts.running,
            TaskStatus::InReview => &mut counts.in_review,
            TaskStatus::WaitingOnYou | TaskStatus::Proposed => &mut counts.needs_you,
            TaskStatus::Failed => &mut counts.failed,
            TaskStatus::Done => &mut counts.done,
            TaskStatus::Queued | TaskStatus::Sleeping | TaskStatus::Cancelled => continue,
        };
        *slot += 1;
    }
    counts
}

/// How the task screen names a status.
#[must_use]
pub fn status_label(status: TaskStatus, waiting_reason: Option<&str>) -> &'static str {
    column_of(status, waiting_reason)
}

impl AppState {
    /// The board of `project` in `space`: its tasks by status, in the
    /// columns Plan.md §5.2 names. Queued, Running, Waiting on you and Done
    /// are always there; the others only when a task is in them.
    #[must_use]
    pub fn board(&self, space: &str, project: &str, when: &When) -> Vec<Column> {
        let tasks = self
            .project(space, project)
            .map(|view| view.tasks.as_slice())
            .unwrap_or_default();
        COLUMNS
            .iter()
            .filter_map(|&(title, always)| {
                let mut matching: Vec<_> = tasks
                    .iter()
                    .filter(|summary| {
                        !summary.task.is_archived()
                            && column_of(
                                summary.task.status,
                                summary.task.waiting_reason.as_deref(),
                            ) == title
                    })
                    .collect();
                let total = matching.len();
                if title == "Done" {
                    matching.sort_by_key(|summary| {
                        std::cmp::Reverse((
                            summary.completed_at.unwrap_or(summary.task.created_at),
                            summary.task.id,
                        ))
                    });
                    matching.truncate(DONE_SHOWN);
                }
                let hidden = total - matching.len();
                let cards: Vec<BoardCard> = matching
                    .into_iter()
                    .map(|summary| {
                        let task = &summary.task;
                        let open = self.open_for(space, task.id).map(|q| &q.decision);
                        let decision = open.map(|decision| decision.id);
                        let options = open
                            .map(|decision| {
                                decision.options.iter().map(|o| o.label.clone()).collect()
                            })
                            .unwrap_or_default();
                        let detail = match (task.status, decision) {
                            (TaskStatus::Queued, _) => {
                                self.waiting_task(space, summary).unwrap_or_default()
                            }
                            (_, Some(id)) => format!("{id} open"),
                            (TaskStatus::Running | TaskStatus::InReview, None) => {
                                summary.machine.clone().unwrap_or_default()
                            }
                            // Claim a follow-up only when one is listed.
                            (TaskStatus::Sleeping, None) => task
                                .waiting_reason
                                .clone()
                                .or_else(|| {
                                    self.follow_up_due(space, project, task.lane_id).map(|due| {
                                        format!(
                                            "sleeping until its follow-up at {}",
                                            when.moment(due)
                                        )
                                    })
                                })
                                .unwrap_or_else(|| "sleeping".to_owned()),
                            (TaskStatus::Done, None) => summary
                                .completed_at
                                .map(|at| when.moment(at))
                                .or_else(|| summary.machine.clone())
                                .unwrap_or_default(),
                            _ => task
                                .waiting_reason
                                .clone()
                                .or_else(|| summary.machine.clone())
                                .unwrap_or_default(),
                        };
                        BoardCard {
                            id: task.id,
                            title: task.title.clone(),
                            meta: if detail.is_empty() {
                                summary.agent.clone()
                            } else {
                                format!("{} · {detail}", summary.agent)
                            },
                            elapsed: work_elapsed(summary, when),
                            can_cancel: !task.status.is_terminal(),
                            can_retry: task.status == TaskStatus::Failed,
                            decision,
                            options,
                            merge: merge_state(task.result.as_ref()),
                            playbooks: task.playbooks.clone(),
                            agent: summary.agent.clone(),
                            step: matches!(task.status, TaskStatus::Running | TaskStatus::InReview)
                                .then(|| {
                                    summary
                                        .latest_step
                                        .as_ref()
                                        .map(|step| step_words(&step.description))
                                })
                                .flatten(),
                            review: task
                                .result
                                .as_ref()
                                .and_then(|result| result.get("pull_request"))
                                .and_then(Json::as_str)
                                .map(str::to_owned),
                            reassign: if task.status == TaskStatus::Queued
                                && task.origin != TaskOrigin::TeamRequest
                            {
                                self.task_agents(space, project)
                                    .into_iter()
                                    .filter(|agent| *agent != summary.agent)
                                    .collect()
                            } else {
                                Vec::new()
                            },
                        }
                    })
                    .collect();
                let proposals = if title == "Proposed" {
                    self.proposals(space, project)
                } else {
                    Vec::new()
                };
                let count = total + proposals.len();
                (always || count != 0).then_some(Column {
                    title,
                    cards,
                    count,
                    more: (hidden > 0).then(|| format!("{hidden} more…")),
                    proposals,
                })
            })
            .collect()
    }

    /// The grouped, filtered, newest-first triage view for the space-wide
    /// `Tasks` screen.
    #[must_use]
    pub fn space_tasks_view(&self, space: &str, when: &When) -> SpaceTasksView {
        let Some(known) = self.space(space) else {
            return SpaceTasksView::default();
        };
        let filter = self.space_task_filter(space);
        let mut projects = std::collections::BTreeSet::new();
        let mut agents = std::collections::BTreeSet::new();
        for summary in &known.tasks {
            projects.insert(summary.project.clone());
            agents.insert(summary.agent.clone());
        }

        // Count per group after project + agent filters (so status chips show
        // accurate counts for the selected project/agent).
        let base_filtered: Vec<&TaskSummary> = known
            .tasks
            .iter()
            .filter(|summary| {
                filter
                    .project
                    .as_deref()
                    .is_none_or(|project| summary.project == project)
                    && filter
                        .agent
                        .as_deref()
                        .is_none_or(|agent| summary.agent == agent)
            })
            .collect();

        let group_counts: Vec<(TaskGroup, usize)> = TaskGroup::ALL
            .into_iter()
            .map(|group| {
                let count = base_filtered
                    .iter()
                    .filter(|summary| TaskGroup::of_task(&summary.task) == group)
                    .count();
                (group, count)
            })
            .filter(|(_, count)| *count > 0)
            .collect();

        let has_active_work = base_filtered.iter().any(|summary| {
            !matches!(
                TaskGroup::of_task(&summary.task),
                TaskGroup::Done | TaskGroup::Archived
            )
        });
        let done_expanded = self.is_done_tasks_expanded(space);

        let mut sections = Vec::new();
        let mut matched = 0usize;
        for group in TaskGroup::ALL {
            if filter.status.is_some_and(|only| only != group) {
                continue;
            }
            let mut matching: Vec<&TaskSummary> = base_filtered
                .iter()
                .copied()
                .filter(|summary| TaskGroup::of_task(&summary.task) == group)
                .collect();
            if matching.is_empty() {
                continue;
            }
            // Newest first by completion time (if any), then creation time, then id.
            matching.sort_by_key(|summary| {
                std::cmp::Reverse((
                    summary.completed_at.unwrap_or(summary.task.created_at),
                    summary.task.id,
                ))
            });
            let total = matching.len();
            matched += total;
            // Archived tasks show only when you ask for them by their filter.
            let collapsed = match group {
                TaskGroup::Done => {
                    filter.status != Some(TaskGroup::Done) && has_active_work && !done_expanded
                }
                TaskGroup::Archived => filter.status != Some(TaskGroup::Archived),
                _ => false,
            };
            let rows = if collapsed {
                Vec::new()
            } else {
                matching
                    .into_iter()
                    .map(|summary| {
                        let task = &summary.task;
                        let status = status_label(task.status, task.waiting_reason.as_deref());
                        let time = work_elapsed(summary, when).unwrap_or_else(|| {
                            when.moment(summary.completed_at.unwrap_or(task.created_at))
                        });
                        TaskTriageRow {
                            id: task.id,
                            title: task.title.clone(),
                            project: summary.project.clone(),
                            agent: summary.agent.clone(),
                            status,
                            group,
                            time,
                            quiet: task.status == TaskStatus::Done || task.is_archived(),
                        }
                    })
                    .collect()
            };
            sections.push(TaskTriageSection {
                group,
                total,
                collapsed,
                rows,
            });
        }

        SpaceTasksView {
            total: known.tasks.len(),
            matched,
            projects: projects.into_iter().collect(),
            agents: agents.into_iter().collect(),
            group_counts,
            sections,
        }
    }

    /// The task screen's waiting banner: why the task waits, led by its
    /// host loss (#953) when its last runs lost their host, and the badge
    /// label to show with it.
    #[must_use]
    pub fn task_waiting_banner(
        &self,
        space: &str,
        detail: &TaskDetail,
        when: &When,
    ) -> Option<(String, &'static str)> {
        let summary = &detail.summary;
        let why = self.waiting_task(space, summary)?;
        let host_lost = (!detail.stopped)
            .then(|| host_loss_status(detail, when))
            .flatten();
        Some(match host_lost {
            Some(lost) => (format!("Host {lost}. {why}"), "Host lost"),
            None => (
                why,
                status_label(summary.task.status, summary.task.waiting_reason.as_deref()),
            ),
        })
    }

    /// The same waiting reason on the board and task page.
    #[must_use]
    pub fn waiting_task(&self, space: &str, summary: &TaskSummary) -> Option<String> {
        if summary.task.status == TaskStatus::Queued {
            return Some(
                self.queued_reason(space, &summary.project, summary)
                    .unwrap_or_else(|| "waiting for a machine".to_owned()),
            );
        }
        summary.task.waiting_reason.clone()
    }

    /// Running and queued work in this space, with active work first.
    #[must_use]
    pub fn in_progress(&self, space: &str, when: &When) -> InProgress {
        let Some(space) = self.space(space) else {
            return InProgress::default();
        };
        let mut rows: Vec<_> = space
            .running
            .iter()
            .map(|task| WorkRow::task_in(&space.name, task, when))
            .chain(space.leads.iter().map(|(project, since)| {
                let elapsed = sidebar_time(when.since(*since));
                WorkRow {
                    destination: Destination::Lead(space.name.clone(), project.clone()),
                    label: format!("{} · lead", clip(project, title_chars(&elapsed) - 7)),
                    title: format!("{project} · lead"),
                    elapsed,
                    status: "Running",
                }
            }))
            .collect();
        rows.extend(
            space
                .tasks
                .iter()
                .filter(|task| task.task.status == TaskStatus::Queued)
                .map(|task| WorkRow::task_in(&space.name, task, when)),
        );
        let more = rows.len().saturating_sub(5);
        rows.truncate(5);
        InProgress { rows, more }
    }

    /// The failed tasks the Inbox lists, with their space: those of the
    /// spaces it shows from the last seven days, newest first, at most
    /// five. The hub reports `completed_at` only for done
    /// tasks, so a failure is dated by when its task was created.
    #[must_use]
    pub fn recent_failures(&self, when: &When) -> Vec<(&str, &TaskSummary)> {
        let since = when.now - std::time::Duration::from_secs(FAILED_DAYS * 24 * 60 * 60);
        let mut failed: Vec<_> = self
            .spaces
            .iter()
            .filter(|space| self.shown(&space.name))
            .flat_map(|space| {
                space
                    .tasks
                    .iter()
                    .map(move |task| (space.name.as_str(), task))
            })
            .filter(|(_, summary)| {
                summary.task.status == TaskStatus::Failed
                    && !summary.task.is_archived()
                    && summary.completed_at.unwrap_or(summary.task.created_at) >= since
            })
            .collect();
        failed.sort_by_key(|(space, summary)| {
            std::cmp::Reverse((
                summary.completed_at.unwrap_or(summary.task.created_at),
                *space,
                summary.task.id,
            ))
        });
        failed.truncate(FAILED_SHOWN);
        failed
    }

    /// Whether [`Self::in_progress`] has work in `project`, past its cap.
    #[must_use]
    pub fn is_working(&self, space: &str, project: &str) -> bool {
        self.space(space).is_some_and(|space| {
            space.leads.iter().any(|(lead, _)| lead == project)
                || space
                    .running
                    .iter()
                    .chain(
                        space
                            .tasks
                            .iter()
                            .filter(|task| task.task.status == TaskStatus::Queued),
                    )
                    .any(|task| task.project == project)
        })
    }

    /// Whether ticking durations are shown by any work view.
    #[must_use]
    pub fn has_ticking_work(&self) -> bool {
        self.spaces.iter().any(|space| {
            !space.running.is_empty()
                || !space.leads.is_empty()
                || space
                    .tasks
                    .iter()
                    .any(|task| task.task.status == TaskStatus::Queued)
        }) || self.projects.values().any(|view| {
            view.tasks
                .iter()
                .any(|row| matches!(row.task.status, TaskStatus::Running | TaskStatus::Queued))
        }) || self
            .tasks
            .values()
            .any(|detail| detail.summary.task.status == TaskStatus::Running)
    }

    /// Whether this task's journal is expanded.
    #[must_use]
    pub fn activity_open(&self, space: &str, task: TaskId) -> bool {
        self.task_activity.contains(&(space.to_owned(), task))
    }

    /// Toggles the task's journal.
    pub fn toggle_activity(&mut self, space: &str, task: TaskId) {
        let key = (space.to_owned(), task);
        if !self.task_activity.remove(&key) {
            self.task_activity.insert(key);
        }
    }

    fn proposals(&self, space: &str, project: &str) -> Vec<ProposalCard> {
        self.queue()
            .iter()
            .filter(|q| {
                q.space == space
                    && q.decision.kind == DecisionKind::Proposal
                    && !q.decision.is_instruction_proposal()
                    && self.project_name(space, q.decision.project_id) == Some(project)
            })
            .map(|q| {
                let decision = &q.decision;
                let proposer =
                    decision
                        .proposed_by
                        .as_deref()
                        .unwrap_or(if decision.task_id.is_some() {
                            "The task’s agent"
                        } else {
                            "Lead"
                        });
                ProposalCard {
                    id: decision.id,
                    title: decision.arguments["title"]
                        .as_str()
                        .unwrap_or(&decision.question)
                        .to_owned(),
                    meta: format!("{proposer} proposes · {}", proposed_assignee(decision)),
                    start: decision
                        .options
                        .iter()
                        .find(|option| option.approves())
                        .map(|option| option.label.clone()),
                    decline: decision
                        .options
                        .iter()
                        .find(|option| {
                            option.effect["approve"] == Json::Bool(false)
                                && option.effect["never_again"] != Json::Bool(true)
                        })
                        .map(|option| option.label.clone()),
                }
            })
            .collect()
    }
}

/// Characters of a title that fit on one sidebar row beside a short time.
const SIDEBAR_CHARS: usize = 18;

/// Characters of title and time together that fit on one sidebar row. The
/// time keeps its full width, so a longer time leaves less for the title.
const ROW_CHARS: usize = 24;

/// Characters of a title, its "…" included, that fit beside `elapsed`.
fn title_chars(elapsed: &str) -> usize {
    SIDEBAR_CHARS
        .min(ROW_CHARS.saturating_sub(elapsed.chars().count()))
        .max(8)
}

/// `elapsed` in the sidebar's narrow form: "< 1 min" for "less than a minute".
fn sidebar_time(elapsed: String) -> String {
    if elapsed == crate::clock::UNDER_A_MINUTE {
        "< 1 min".to_owned()
    } else {
        elapsed
    }
}

/// `text` cut to `chars` characters, ending in "…" when cut.
fn clip(text: &str, chars: usize) -> String {
    match text.char_indices().nth(chars) {
        Some((at, _)) => format!("{}…", text[..at].trim_end()),
        None => text.to_owned(),
    }
}

/// A compact row that opens a task or a lead conversation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkRow {
    /// The page to open.
    pub destination: Destination,
    /// The task or lead's display title.
    pub title: String,
    /// The title cut to fit the sidebar's one line.
    pub label: String,
    /// Time elapsed from the start or enqueue.
    pub elapsed: String,
    /// The display status.
    pub status: &'static str,
}

impl WorkRow {
    fn task_in(space: &str, summary: &TaskSummary, when: &When) -> Self {
        let elapsed = sidebar_time(work_elapsed(summary, when).unwrap_or_default());
        Self {
            destination: Destination::Task(space.to_owned(), summary.task.id),
            label: clip(&summary.task.title, title_chars(&elapsed)),
            title: summary.task.title.clone(),
            elapsed,
            status: status_label(summary.task.status, summary.task.waiting_reason.as_deref()),
        }
    }
}

/// The sidebar's visible work and count beyond its cap.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct InProgress {
    /// Up to five rows.
    pub rows: Vec<WorkRow>,
    /// Number of remaining rows.
    pub more: usize,
}

/// The elapsed time shown for running and queued work.
#[must_use]
pub fn work_elapsed(summary: &TaskSummary, when: &When) -> Option<String> {
    work_started(summary).map(|start| when.since(start))
}

/// The start behind a task's running or queued duration.
#[must_use]
pub fn work_started(summary: &TaskSummary) -> Option<Timestamp> {
    match summary.task.status {
        TaskStatus::Queued => Some(summary.task.created_at),
        TaskStatus::Running | TaskStatus::InReview => summary.running_since,
        _ => None,
    }
}

/// Display data for the task header.
#[derive(Debug, PartialEq, Eq)]
pub struct TaskHeader {
    /// Badge text.
    pub status: &'static str,
    /// Single line with the most recent run's timing and assignment.
    pub meta: String,
    /// The task's origin and repositories.
    pub context: Vec<String>,
    /// The current progress or quiet warning.
    pub latest: Option<LatestStep>,
    /// Active space skill playbook slugs on this task.
    pub playbooks: Vec<String>,
}

/// How long a running task or lead can go without a new step before the UI
/// warns that it has been quiet (10 minutes).
pub const QUIET_AFTER: std::time::Duration = std::time::Duration::from_secs(600);

/// A live line with its warning state.
#[derive(Debug, PartialEq, Eq)]
pub struct LatestStep {
    /// Copy for the live line.
    pub text: String,
    /// Whether the run has had no step for ten minutes or more.
    pub quiet: bool,
}

/// Builds the task header against the display clock.
#[must_use]
pub fn task_header(detail: &TaskDetail, when: &When) -> TaskHeader {
    let summary = &detail.summary;
    let running = summary.task.status == TaskStatus::Running
        || (summary.task.status == TaskStatus::InReview && summary.running_since.is_some());
    let run = if running {
        detail
            .runs
            .iter()
            .rfind(|row| row.run.status == RunStatus::Active)
    } else {
        detail.runs.last()
    };
    let host_lost = (!detail.stopped)
        .then(|| host_loss_status(detail, when))
        .flatten();
    let status = match (detail.stopped, running) {
        (true, true) => "Stopping",
        (true, false) => "Stopped",
        _ if host_lost.is_some() => "Host lost",
        _ => status_label(summary.task.status, summary.task.waiting_reason.as_deref()),
    };
    let machine = run
        .map(|row| row.machine.as_str())
        .or(summary.machine.as_deref());
    // The model the run asked for (#629); none is the backend's own default.
    let backend = run.and_then(|row| {
        let backend = row.run.backend?;
        Some(match &row.run.model {
            Some(model) => format!("{backend} · {model}"),
            None => format!("{backend} · default model"),
        })
    });
    let mut meta = format!(
        "{} · {} · {}",
        summary.agent,
        machine.unwrap_or("no machine yet"),
        backend.as_deref().unwrap_or("no backend yet")
    );
    let start = if running {
        summary
            .running_since
            .or_else(|| run.map(|row| row.run.started_at))
    } else {
        run.map(|row| row.run.started_at)
    };
    if let Some(start) = start {
        meta.push_str(&format!(" · started {}", when.time(start)));
        if running {
            meta.push_str(&format!(" · running for {}", when.since(start)));
        } else if let Some(end) = run.and_then(|row| row.run.ended_at) {
            meta.push_str(&format!(
                " · took {}",
                duration(end.saturating_since(start))
            ));
        }
    }
    if let Some(host_lost) = &host_lost {
        meta.push_str(&format!(" · host {host_lost}"));
    }
    let latest = running.then(|| {
        let step = summary.latest_step.as_ref();
        let since = step.map(|step| step.at).or(start);
        let quiet = since.is_some_and(|at| when.now.saturating_since(at) >= QUIET_AFTER);
        let text = match (quiet, step, since) {
            (true, _, Some(at)) => format!("Quiet for {}", when.since(at)),
            (_, Some(step), _) => {
                format!(
                    "{} · {} ago",
                    step_words(&step.description),
                    when.since(step.at)
                )
            }
            _ => "Waiting for the first step.".to_owned(),
        };
        LatestStep { text, quiet }
    });
    let mut context = detail.repositories.clone();
    context.push(origin(detail));
    TaskHeader {
        status,
        meta,
        context,
        latest,
        playbooks: summary.task.playbooks.clone(),
    }
}

/// Structured key-value metadata shown in the task inspector's Details section.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskDetails {
    /// The agent assigned to the task.
    pub agent: String,
    /// The machine running or last used by the task, if any.
    pub machine: Option<String>,
    /// The backend of the active or most recent run, if any.
    pub backend: Option<String>,
    /// The model requested by the active or most recent run (`"Default"` when a
    /// backend ran without an explicit model; `None` before any backend runs).
    pub model: Option<String>,
    /// Whether `model` is the backend's implicit default rather than an explicit name.
    pub model_is_default: bool,
    /// Repositories attached to this task.
    pub repositories: Vec<String>,
    /// Compact label for who or what requested the task.
    pub requested_by: String,
    /// When the task was created.
    pub created: String,
    /// When the active or most recent run started, if any.
    pub started: Option<String>,
    /// Elapsed or completed duration label and formatted value, if any.
    pub duration: Option<(&'static str, String)>,
    /// Parent task id when this task is a subtask.
    pub parent: Option<TaskId>,
    /// Active space skill playbook slugs on this task.
    pub playbooks: Vec<String>,
}

/// Builds structured inspector details for a task against the display clock.
#[must_use]
pub fn task_details(detail: &TaskDetail, when: &When) -> TaskDetails {
    let summary = &detail.summary;
    let running = summary.task.status == TaskStatus::Running
        || (summary.task.status == TaskStatus::InReview && summary.running_since.is_some());
    let run = if running {
        detail
            .runs
            .iter()
            .rfind(|row| row.run.status == RunStatus::Active)
    } else {
        detail.runs.last()
    };
    let machine = run
        .map(|row| row.machine.clone())
        .or_else(|| summary.machine.clone());
    let backend = run
        .and_then(|row| row.run.backend)
        .map(|kind| kind.to_string());
    let (model, model_is_default) = match run.and_then(|row| row.run.backend) {
        Some(_) => match run.and_then(|row| row.run.model.as_ref()) {
            Some(model) => (Some(model.clone()), false),
            None => (Some("Default".to_owned()), true),
        },
        None => (None, false),
    };
    let start = if running {
        summary
            .running_since
            .or_else(|| run.map(|row| row.run.started_at))
    } else {
        run.map(|row| row.run.started_at)
    };
    let duration = if let Some(start) = start {
        if running {
            Some(("Running", when.since(start)))
        } else {
            run.and_then(|row| row.run.ended_at)
                .map(|end| ("Duration", duration(end.saturating_since(start))))
        }
    } else if summary.task.status == TaskStatus::Queued {
        Some(("Queued", when.since(summary.task.created_at)))
    } else {
        None
    };
    TaskDetails {
        agent: summary.agent.clone(),
        machine,
        backend,
        model,
        model_is_default,
        repositories: detail.repositories.clone(),
        requested_by: requested_by_label(detail),
        created: when.moment(summary.task.created_at),
        started: start.map(|at| when.moment(at)),
        duration,
        parent: summary.task.parent_task_id,
        playbooks: summary.task.playbooks.clone(),
    }
}

fn requested_by_label(detail: &TaskDetail) -> String {
    match detail.summary.task.origin {
        TaskOrigin::User => "You".to_owned(),
        TaskOrigin::TeamRequest => "Project team".to_owned(),
        TaskOrigin::UserRoutine => "Your routine".to_owned(),
        TaskOrigin::Event => "Outside event".to_owned(),
        TaskOrigin::Agent => "An agent".to_owned(),
        TaskOrigin::Accepted => format!(
            "{} (accepted by you)",
            detail.proposed_by.as_deref().unwrap_or("An agent")
        ),
    }
}

/// Returns the task's goal when it carries detail beyond the title itself.
#[must_use]
pub fn task_goal(detail: &TaskDetail) -> Option<String> {
    let goal = detail.summary.task.goal.trim();
    if goal.is_empty() || goal == detail.summary.task.title.trim() {
        None
    } else {
        Some(goal.to_owned())
    }
}

/// Visual tone for a terminal task's top outcome banner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskOutcomeTone {
    /// Completed successfully.
    Done,
    /// Ended with a failure.
    Failed,
    /// Cancelled before completion.
    Cancelled,
}

/// Prominent outcome banner shown near the top of a finished, failed, or cancelled task.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskOutcomeBanner {
    /// Semantic tone for styling and iconography.
    pub tone: TaskOutcomeTone,
    /// Short section heading (`"Result"`, `"Task failed"`, or `"Cancelled"`).
    pub heading: &'static str,
    /// Summary or error copy.
    pub body: String,
}

/// Builds a prominent outcome banner for terminal tasks when useful copy exists.
#[must_use]
pub fn task_outcome_banner(detail: &TaskDetail) -> Option<TaskOutcomeBanner> {
    let task = &detail.summary.task;
    let result_text = |field: &str| {
        task.result
            .as_ref()
            .and_then(|result| result.get(field))
            .and_then(Json::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
    };
    match task.status {
        TaskStatus::Done => result_text("summary").map(|body| TaskOutcomeBanner {
            tone: TaskOutcomeTone::Done,
            heading: "Result",
            body,
        }),
        TaskStatus::Failed => {
            let body = result_text("summary")
                .or_else(|| result_text("error"))
                .or_else(|| {
                    detail
                        .runs
                        .iter()
                        .rev()
                        .find(|row| row.run.status == RunStatus::Failed)
                        .and_then(|row| row.run.error.as_deref())
                        .map(str::trim)
                        .filter(|text| !text.is_empty())
                        .map(str::to_owned)
                })
                .unwrap_or_else(|| "The task failed without reporting a reason.".to_owned());
            Some(TaskOutcomeBanner {
                tone: TaskOutcomeTone::Failed,
                heading: "Task failed",
                body,
            })
        }
        TaskStatus::Cancelled => {
            let dependency = task.result.as_ref().and_then(|result| {
                serde_json::from_value::<TaskId>(result.get("cancelled_by_dependency")?.clone())
                    .ok()
            });
            let body = dependency.map(|id| {
                let failed = result_text("dependency_status").as_deref() == Some("failed");
                let ending = if failed { "failed" } else { "was cancelled" };
                format!("Prerequisite {id} {ending}. Open it in Related. Retrying a prerequisite does not reopen this cancelled task.")
            }).or_else(|| result_text("summary"));
            body.map(|body| TaskOutcomeBanner {
                tone: TaskOutcomeTone::Cancelled,
                heading: "Cancelled",
                body,
            })
        }
        _ => None,
    }
}

/// Structured usage metrics shown in the task inspector's Usage section.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskUsage {
    /// Total number of runs recorded for this task.
    pub runs: usize,
    /// Combined duration across all runs, when `runs > 0`.
    pub total_time: Option<String>,
    /// Formatted input token total when reported by at least one run.
    pub input_tokens: Option<String>,
    /// Formatted output token total when reported by at least one run.
    pub output_tokens: Option<String>,
    /// Formatted USD cost total when reported by at least one run.
    pub cost: Option<String>,
    /// Quiet explanatory note when runs exist without reported tokens or cost.
    pub note: Option<&'static str>,
}

/// Builds structured usage rows for the task inspector against the display clock.
#[must_use]
pub fn task_usage(detail: &TaskDetail, when: &When) -> TaskUsage {
    if detail.runs.is_empty() {
        return TaskUsage {
            runs: 0,
            total_time: None,
            input_tokens: None,
            output_tokens: None,
            cost: None,
            note: None,
        };
    }
    let took = detail
        .runs
        .iter()
        .map(|run| {
            let ended = run.run.ended_at.unwrap_or(when.now);
            ended.saturating_since(run.run.started_at)
        })
        .sum();
    let reported: Vec<_> = detail
        .runs
        .iter()
        .filter_map(|row| row.usage.as_ref())
        .collect();
    let sum_tokens = |extract: fn(&threadlane_core::client::RunUsage) -> Option<u64>| {
        let counts: Vec<_> = reported.iter().filter_map(|u| extract(u)).collect();
        (!counts.is_empty()).then(|| {
            let total: u128 = counts.into_iter().map(u128::from).sum();
            format!(
                "{} {}",
                format_count(total),
                count_form(total, "token", "tokens")
            )
        })
    };
    let input_tokens = sum_tokens(|u| u.input_tokens);
    let output_tokens = sum_tokens(|u| u.output_tokens);
    let mut costs = reported.iter().filter_map(|u| u.cost_usd).peekable();
    let cost = costs
        .peek()
        .is_some()
        .then(|| crate::format_usd(costs.sum::<f64>()));
    let note = (input_tokens.is_none() && output_tokens.is_none() && cost.is_none())
        .then_some("The backend has not reported tokens or cost.");
    TaskUsage {
        runs: detail.runs.len(),
        total_time: Some(duration(took)),
        input_tokens,
        output_tokens,
        cost,
        note,
    }
}

/// What a live feed row reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MilestoneKind {
    /// A file the agent changed.
    File,
    /// A command it ran.
    Command,
    /// A test command that returned.
    TestsPassed,
    /// A test command that failed.
    TestsFailed,
    /// A command or the run that failed.
    Failed,
}

/// One row of the task's live feed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Milestone {
    pub kind: MilestoneKind,
    /// The file, the command, or what failed.
    pub text: String,
    pub at: Timestamp,
    /// A command the agent ran, whatever its outcome.
    pub command: bool,
}

/// Tools that change files, by the names each backend reports.
const FILE_TOOLS: [&str; 6] = [
    "Edit",
    "Write",
    "MultiEdit",
    "NotebookEdit",
    "file_change",
    "apply_patch",
];

/// Tools that run a shell command.
const COMMAND_TOOLS: [&str; 4] = ["Bash", "command_execution", "shell", "exec_command"];

/// A run step as a person would say it: `Running cargo test` for
/// `Called Bash · cargo test`, `Checking tasks` for the lead's
/// `list_tasks`, and `Working on the next step` for the bare
/// `Tool returned` that follows every call.
#[must_use]
pub fn step_words(description: &str) -> String {
    match description {
        "Tool returned" => return "Working on the next step".to_owned(),
        "Tool failed" => return "A step failed; working around it".to_owned(),
        _ => {}
    }
    let Some(called) = description.strip_prefix("Called ") else {
        return description.to_owned();
    };
    let (tool, target) = called.split_once(" · ").unwrap_or((called, ""));
    let tool = tool.rsplit("__").next().unwrap_or(tool);
    let verb = if COMMAND_TOOLS.contains(&tool) {
        "Running"
    } else if FILE_TOOLS.contains(&tool) {
        "Editing"
    } else {
        match tool {
            "memory_view" if target.is_empty() => return "Reading memory".to_owned(),
            "Read" | "memory_view" => "Reading",
            "Grep" | "Glob" => "Searching",
            "list_tasks" => return "Checking tasks".to_owned(),
            "create_task" => return "Creating a task".to_owned(),
            "github_cli" => return "Checking GitHub".to_owned(),
            "pr_review_status" => return "Checking PR review".to_owned(),
            "send_message" => return "Writing reply".to_owned(),
            "WebFetch" | "WebSearch" => "Looking up",
            _ if target.is_empty() => return format!("Using {tool}"),
            _ => return format!("Using {tool} · {target}"),
        }
    };
    if target.is_empty() {
        verb.to_owned()
    } else {
        format!("{verb} {target}")
    }
}

/// The milestones among a run's steps, oldest first: files touched,
/// commands run, and whether test commands passed. Reading, thinking and
/// messages are left to the timeline.
#[must_use]
pub fn milestones<'a>(steps: impl IntoIterator<Item = &'a RunStep>) -> Vec<Milestone> {
    let mut rows = Vec::new();
    // The command the next tool result answers.
    // shortcut: pairs a result with the command just before it; upgrade to
    // call ids if parallel tool calls interleave their results.
    let mut pending: Option<String> = None;
    for step in steps {
        let row = |kind, text: &str| Milestone {
            kind,
            text: text.to_owned(),
            at: step.at,
            command: false,
        };
        match step.kind.as_str() {
            "tool_use" => {
                pending = None;
                let called = step.description.strip_prefix("Called ").unwrap_or_default();
                let (tool, target) = called.split_once(" · ").unwrap_or((called, ""));
                let target = if target.is_empty() { tool } else { target };
                if FILE_TOOLS.contains(&tool) {
                    rows.push(row(MilestoneKind::File, target));
                } else if COMMAND_TOOLS.contains(&tool) {
                    rows.push(Milestone {
                        command: true,
                        ..row(MilestoneKind::Command, target)
                    });
                    pending = Some(target.to_owned());
                }
            }
            "tool_result" => {
                if let Some(command) = pending.take() {
                    let failed = step.description == "Tool failed";
                    let kind = match (is_test(&command), failed) {
                        (true, false) => MilestoneKind::TestsPassed,
                        (true, true) => MilestoneKind::TestsFailed,
                        (false, true) => MilestoneKind::Failed,
                        (false, false) => continue,
                    };
                    // One row per command: its outcome replaces the "Ran" row
                    // instead of repeating the command under it.
                    match rows.last_mut() {
                        Some(last) if last.command && last.text == command => {
                            last.kind = kind;
                            last.at = step.at;
                        }
                        _ => rows.push(Milestone {
                            command: true,
                            ..row(kind, &command)
                        }),
                    }
                }
            }
            "failed" => rows.push(row(MilestoneKind::Failed, &step.description)),
            _ => {}
        }
    }
    rows
}

fn is_test(command: &str) -> bool {
    command.split_whitespace().any(|word| {
        matches!(
            word,
            "test" | "tests" | "pytest" | "nextest" | "vitest" | "jest"
        )
    })
}

/// A feed row and the identical rows just before it, folded into one:
/// seven passing shards read as "Tests passed ×7", not seven rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoldedMilestone {
    /// The newest of the run of rows.
    pub row: Milestone,
    /// How many rows it stands for, at least 1.
    pub count: usize,
    /// When the first of them happened.
    pub first: Timestamp,
}

/// Folds runs of rows with the same kind and text, oldest first in and out.
#[must_use]
pub fn fold_repeats(rows: Vec<Milestone>) -> Vec<FoldedMilestone> {
    let mut folded: Vec<FoldedMilestone> = Vec::new();
    for row in rows {
        match folded.last_mut() {
            Some(last) if last.row.kind == row.kind && last.row.text == row.text => {
                last.count += 1;
                last.row = row;
            }
            _ => folded.push(FoldedMilestone {
                first: row.at,
                count: 1,
                row,
            }),
        }
    }
    folded
}

/// The feed as one line once the task has finished: `3 files · 5 commands
/// · tests passing`.
#[must_use]
pub fn milestone_summary(rows: &[Milestone]) -> String {
    let mut files: Vec<_> = rows
        .iter()
        .filter(|row| row.kind == MilestoneKind::File)
        .map(|row| row.text.as_str())
        .collect();
    files.sort_unstable();
    files.dedup();
    let commands = rows.iter().filter(|row| row.command).count();
    let mut parts = vec![
        format!(
            "{} {}",
            files.len(),
            count_form(files.len(), "file touched", "files touched")
        ),
        format!(
            "{commands} {}",
            count_form(commands, "command run", "commands run")
        ),
    ];
    if let Some(last) = rows.iter().rev().find(|row| {
        matches!(
            row.kind,
            MilestoneKind::TestsPassed | MilestoneKind::TestsFailed
        )
    }) {
        parts.push(
            if last.kind == MilestoneKind::TestsPassed {
                "tests passing"
            } else {
                "tests failing"
            }
            .to_owned(),
        );
    }
    parts.join(" · ")
}

/// Rows of the task's journal, grouped newest run first.
#[must_use]
pub fn activity_runs(detail: &TaskDetail, when: &When) -> Vec<(String, Vec<String>)> {
    detail
        .runs
        .iter()
        .rev()
        .filter(|row| !row.steps.is_empty())
        .map(|row| {
            let title = format!("Run {} · {}", row.run.id, when.moment(row.run.started_at));
            let steps = row
                .steps
                .iter()
                .map(|step| format!("{} · {}", when.moment(step.at), step.description))
                .collect();
            (title, steps)
        })
        .collect()
}

/// How long the task's active run has been working, if the hub reported a start.
#[must_use]
pub fn running_elapsed(summary: &TaskSummary, when: &When) -> Option<String> {
    if !matches!(
        summary.task.status,
        TaskStatus::Running | TaskStatus::InReview
    ) {
        return None;
    }
    summary.running_since.map(|since| when.since(since))
}

/// The task screen's header chips: agent, backend, machine, repositories,
/// branch, origin, status (Plan.md §11.1 "Task").
#[must_use]
pub fn chips(detail: &TaskDetail, when: &When) -> Vec<String> {
    let summary = &detail.summary;
    let task = &summary.task;
    let backend = detail
        .runs
        .iter()
        .rev()
        .find_map(|run| run.run.backend)
        .map_or_else(|| "no backend yet".to_owned(), |kind| kind.to_string());
    let mut chips = vec![
        summary.agent.clone(),
        backend,
        summary
            .machine
            .clone()
            .unwrap_or_else(|| "no machine yet".to_owned()),
    ];
    chips.extend(detail.repositories.iter().cloned());
    chips.push(detail.branch.clone());
    chips.push(origin(detail));
    let host_lost = host_loss_status(detail, when);
    let status = if detail.stopped {
        if task.status == TaskStatus::Running {
            "Stopping"
        } else {
            "Stopped"
        }
    } else if let Some(host_lost) = &host_lost {
        chips.push(format!("Host {host_lost}"));
        return chips;
    } else {
        status_label(task.status, task.waiting_reason.as_deref())
    };
    chips.push(running_elapsed(summary, when).map_or_else(
        || status.to_owned(),
        |elapsed| format!("{status} · {elapsed}"),
    ));
    chips
}

/// Why a task waits to run again when its last run's host was lost
/// (#953), such as "lost 3 times in a row · retrying at 14:05", to follow
/// "Host" or "host"; `None` otherwise, including while a run is active.
#[must_use]
pub fn host_loss_status(detail: &TaskDetail, when: &When) -> Option<String> {
    let task = &detail.summary.task;
    let waiting = task.status == TaskStatus::Queued
        || (task.status == TaskStatus::InReview && detail.summary.running_since.is_none());
    if !waiting {
        return None;
    }
    let lost = |row: &threadlane_core::client::RunSummary| {
        row.run.status == RunStatus::Abandoned
            && row
                .run
                .failure
                .is_some_and(|class| class.category == FailureCategory::HostLost)
    };
    let streak = detail.runs.iter().rev().take_while(|row| lost(row)).count();
    if streak == 0 {
        return None;
    }
    let mut text = if streak == 1 {
        "lost".to_owned()
    } else {
        format!("lost {streak} times in a row")
    };
    match detail.retry_after {
        Some(at) if at > when.now => text.push_str(&format!(" · retrying at {}", when.time(at))),
        _ => text.push_str(" · retrying"),
    }
    Some(text)
}

fn origin(detail: &TaskDetail) -> String {
    match detail.summary.task.origin {
        TaskOrigin::User => "Requested by you",
        TaskOrigin::TeamRequest => "Assigned to the project team",
        TaskOrigin::UserRoutine => "From your routine",
        TaskOrigin::Event => "From an outside event",
        TaskOrigin::Agent => "Started by an agent",
        TaskOrigin::Accepted => {
            return format!(
                "Proposed by {}, accepted by you",
                detail.proposed_by.as_deref().unwrap_or("an agent")
            );
        }
    }
    .to_owned()
}

/// The tools whose approved call pushes the task's branch or fast-forwards a pull request.
const PUBLISHING: [&str; 3] = [
    "publish_branch",
    "open_pull_request",
    "fast_forward_pull_request",
];

/// The task screen's "Usage" card: how many runs, how long they took, and
/// what the hub says of tokens and cost.
#[must_use]
pub fn usage(detail: &TaskDetail, when: &When) -> Vec<String> {
    if detail.runs.is_empty() {
        return vec!["No runs".to_owned()];
    }
    let took = detail
        .runs
        .iter()
        .map(|run| {
            let ended = run.run.ended_at.unwrap_or(when.now);
            ended.saturating_since(run.run.started_at)
        })
        .sum();
    let run_count = detail.runs.len();
    let runs = count_form(run_count, "run", "runs");
    let reported: Vec<_> = detail
        .runs
        .iter()
        .filter_map(|row| row.usage.as_ref())
        .collect();
    let mut fields = Vec::new();
    for (direction, counts) in [
        (
            "input",
            reported
                .iter()
                .filter_map(|u| u.input_tokens)
                .collect::<Vec<_>>(),
        ),
        (
            "output",
            reported
                .iter()
                .filter_map(|u| u.output_tokens)
                .collect::<Vec<_>>(),
        ),
    ] {
        if !counts.is_empty() {
            let total: u128 = counts.into_iter().map(u128::from).sum();
            let tokens = count_form(total, "token", "tokens");
            fields.push(format!("{} {direction} {tokens}", format_count(total)));
        }
    }
    let mut costs = reported.iter().filter_map(|u| u.cost_usd).peekable();
    if costs.peek().is_some() {
        fields.push(crate::format_usd(costs.sum::<f64>()));
    }
    let totals = if fields.is_empty() {
        "The backend has not reported tokens or cost.".to_owned()
    } else {
        format!("Reported usage · {}", fields.join(" · "))
    };
    vec![format!("{run_count} {runs} · {}", duration(took)), totals]
}

/// The task screen's "Changes" card: its branch and whether it is published.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Changes {
    /// The branch it works on.
    pub branch: String,
    /// `Pushed`, `Not pushed`, `Waiting on you to push (D-0012)`, ...
    pub state: String,
    /// The pull request opened for it, if any.
    pub pull_request: Option<String>,
    /// Whether its branch merges into its base, from [`merge_state`].
    pub merge: Option<String>,
    /// Optional bounded diff previews recorded on the task's merge checks.
    pub diffs: Vec<DiffPreview>,
}

fn parse_merge_checks(result: Option<&Json>) -> Option<Vec<MergeCheck>> {
    serde_json::from_value(result?.get(MERGE_CHECKS)?.clone()).ok()
}

fn format_merge_checks(checks: &[MergeCheck]) -> Option<String> {
    let several = checks.len() > 1;
    let lines: Vec<String> = checks
        .iter()
        .map(|check| {
            let mut line = if check.clean() {
                let short = check.base.get(..7).unwrap_or(&check.base);
                format!("Merges cleanly into {} at {short}", check.branch)
            } else {
                format!(
                    "Conflicts with {}: {}",
                    check.branch,
                    check.conflicts.join(", ")
                )
            };
            if let Some(revision) = check.revision.as_deref() {
                let short = revision.get(..7).unwrap_or(revision);
                line.push_str(&format!(" (checked {short})"));
            }
            if several {
                format!("{}: {line}", check.repository)
            } else {
                line
            }
        })
        .collect();
    (!lines.is_empty()).then(|| lines.join(" · "))
}

/// Where a task's branches stood against their bases when it last finished
/// (docs/merge-help.md decision 4): `Merges cleanly into main at 1a2b3c4`
/// or `Conflicts with main: src/a.rs, src/b.rs`, one per repository, named
/// when there are several. `None` before a check was recorded.
#[must_use]
pub fn merge_state(result: Option<&Json>) -> Option<String> {
    let checks = parse_merge_checks(result)?;
    format_merge_checks(&checks)
}

/// Its branch and publish state, from its result and the outcomes of the
/// decisions to push it.
#[must_use]
pub fn changes(detail: &TaskDetail) -> Changes {
    let result = detail.summary.task.result.as_ref();
    let text = |json: Option<&Json>, field: &str| {
        json.and_then(|json| json.get(field))
            .and_then(Json::as_str)
            .map(str::to_owned)
    };
    let mut pushed = text(result, "branch").is_some();
    let mut pull_request = text(result, "pull_request");
    let mut last = None;
    for decision in detail
        .decisions
        .iter()
        .filter(|decision| PUBLISHING.contains(&decision.tool.as_str()))
    {
        let outcome = decision.outcome.as_ref();
        let performed = outcome.and_then(|outcome| outcome.get("performed"));
        last = Some(match (decision.status, performed) {
            (_, Some(Json::Bool(true))) => {
                pushed = true;
                pull_request = text(outcome, "pull_request").or(pull_request);
                "Pushed".to_owned()
            }
            (_, Some(_)) => format!(
                "Not pushed: {}",
                text(outcome, "error").unwrap_or_else(|| "the push failed".to_owned())
            ),
            (DecisionStatus::Pending, _) => format!("Waiting on you to push ({})", decision.id),
            (DecisionStatus::Answered, _) if !decision.approved() => {
                format!("Not pushed: you declined {}", decision.id)
            }
            (DecisionStatus::Answered, _) => "Pushing…".to_owned(),
            (DecisionStatus::Expired | DecisionStatus::Cancelled, _) => {
                format!("Not pushed: {} was not answered", decision.id)
            }
        });
    }
    let state = match (&pull_request, pushed, last) {
        (Some(_), _, _) => "Pushed · pull request opened".to_owned(),
        (None, true, _) => "Pushed".to_owned(),
        (None, false, Some(last)) => last,
        (None, false, None) => "Not pushed".to_owned(),
    };
    let checks = parse_merge_checks(result).unwrap_or_default();
    let merge = format_merge_checks(&checks);
    let diffs = checks.into_iter().filter_map(|check| check.diff).collect();
    Changes {
        branch: detail.branch.clone(),
        state,
        pull_request,
        merge,
        diffs,
    }
}

/// One entry of a task's timeline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Moment {
    /// Stable identity within the timeline.
    pub id: String,
    /// When, as the app shows it.
    pub time: String,
    /// What happened.
    pub text: String,
    /// The underlying message, when it can be copied or quoted.
    pub message: Option<String>,
}

/// A task's timeline, newest first, from what its hub has: its result,
/// each run with its machine, backend, duration and outcome, each decision
/// asked and answered, messages, and its creation last.
#[must_use]
pub fn timeline(detail: &TaskDetail, when: &When) -> Vec<Moment> {
    task_moments(detail, when, |_, _| true, std::iter::empty())
}

impl AppState {
    /// The visible task timeline, newest first, including local sends that
    /// are still pending.
    #[must_use]
    pub fn task_timeline(&self, space: &str, detail: &TaskDetail, when: &When) -> Vec<Moment> {
        let destination = Destination::Task(space.to_owned(), detail.summary.task.id);
        task_moments(
            detail,
            when,
            |text, at| !self.has_optimistic_copy(&destination, text, &[], at),
            self.outgoing()
                .filter(|send| send.destination == destination)
                .map(|send| {
                    (
                        send.at,
                        format!("sending-{}", send.id),
                        format!("You · Sending…\n\n{}", send.text),
                        None,
                    )
                }),
        )
    }
}

fn task_moments(
    detail: &TaskDetail,
    when: &When,
    show_owner: impl Fn(&str, Timestamp) -> bool,
    sending: impl Iterator<Item = (Timestamp, String, String, Option<String>)>,
) -> Vec<Moment> {
    let summary = &detail.summary;
    let task = &summary.task;
    let mut moments = vec![(
        task.created_at,
        "created".to_owned(),
        format!("Created: {}. {}.", task.title, origin(detail)),
        None,
    )];
    for run in &detail.runs {
        let run_summary = &run.run;
        let backend = run_summary
            .backend
            .map_or_else(String::new, |kind| format!(" with {kind}"));
        let agent = detail
            .reviews
            .iter()
            .find(|review| Some(review.reviewer) == run_summary.agent_id)
            .map_or(summary.agent.as_str(), |review| {
                review.reviewer_name.as_str()
            });
        let on = format!("{agent} on {}{backend}", run.machine);
        let text = match run_summary.status {
            RunStatus::Active => {
                format!("{on}: working for {}", when.since(run_summary.started_at))
            }
            status => {
                let ended = run_summary.ended_at.unwrap_or(run_summary.started_at);
                let took = duration(ended.saturating_since(run_summary.started_at));
                let outcome = match (status, run_summary.outcome) {
                    (RunStatus::Committed, Some(RunOutcome::Sent)) => "reported back".to_owned(),
                    (RunStatus::Committed, Some(RunOutcome::Deferred)) => {
                        "stopped to ask you".to_owned()
                    }
                    (RunStatus::Committed, _) => "ended quietly".to_owned(),
                    (RunStatus::Stopped, _) => "stopped by you".to_owned(),
                    // The task waits for the reset or another backend,
                    // keeping its work (#847); only the run stopped.
                    (RunStatus::Failed, _)
                        if run_summary.error.as_deref() == Some(USAGE_LIMIT_STOP) =>
                    {
                        "paused at the model account's usage limit; its work is kept".to_owned()
                    }
                    (RunStatus::Failed, _) => {
                        // The sanitized cause first (#934), then the backend's text.
                        let cause = run_summary.failure.map(|class| {
                            let retry = if class.retry_safe {
                                "safe to retry"
                            } else {
                                "retrying unchanged may not help"
                            };
                            format!(" ({}, {retry})", class.category.label())
                        });
                        let cause = cause.unwrap_or_default();
                        format!(
                            "failed{cause}: {}",
                            run_summary.error.as_deref().unwrap_or("no reason given")
                        )
                    }
                    // Its host went away, not the work (#953): say what
                    // was kept, or where the work waits.
                    (RunStatus::Abandoned, _)
                        if run_summary
                            .failure
                            .is_none_or(|class| class.category == FailureCategory::HostLost) =>
                    {
                        let kept = run.kept_work.as_ref().map_or_else(
                            || {
                                format!(
                                    "any uncommitted work stays on {} until the next run there \
                                     commits it",
                                    run.machine
                                )
                            },
                            threadlane_core::model::KeptWork::describe,
                        );
                        format!("lost its host before it finished; {kept}")
                    }
                    _ => "was abandoned when its machine was lost".to_owned(),
                };
                format!("{on}: worked for {took}, {outcome}")
            }
        };
        moments.push((
            run_summary.started_at,
            format!("run-{}", run_summary.id),
            text,
            None,
        ));
    }
    for review in &detail.reviews {
        let ids: Vec<_> = review
            .revisions
            .iter()
            .map(|revision| revision.commit.get(..7).unwrap_or(&revision.commit))
            .collect();
        let revision = if ids.is_empty() {
            String::new()
        } else {
            format!(" · {}", ids.join(", "))
        };
        moments.push((
            review.submitted_at,
            format!("review-request-{}", review.submission),
            format!("Sent to {} for review{revision}", review.reviewer_name),
            None,
        ));
        if let (Some(verdict), Some(at)) = (review.verdict, review.decided_at) {
            let label = match verdict {
                threadlane_core::model::TaskReviewVerdict::Approved => "approved",
                threadlane_core::model::TaskReviewVerdict::ChangesRequested => "requested changes",
            };
            moments.push((
                at,
                format!("review-result-{}", review.submission),
                format!(
                    "{} {label}{revision}\n\n{}",
                    review.reviewer_name,
                    review.feedback.as_deref().unwrap_or_default()
                ),
                None,
            ));
        }
    }
    for decision in &detail.decisions {
        if decision
            .answer
            .as_ref()
            .is_some_and(|answer| answer["by_default"] == true)
        {
            moments.push((
                decision.created_at,
                format!("asked-{}", decision.id),
                format!("Allowed {} by default: {}", decision.id, decision.question),
                None,
            ));
            continue;
        }
        moments.push((
            decision.created_at,
            format!("asked-{}", decision.id),
            format!("Asked {}: {}", decision.id, decision.question),
            None,
        ));
        let answered_at = decision
            .answer
            .as_ref()
            .and_then(|answer| answer.get("answered_at"))
            .and_then(Json::as_i64)
            .map(Timestamp::from_millis);
        match (decision.status, answered_at) {
            (DecisionStatus::Answered, Some(at)) => {
                let label = decision
                    .chosen()
                    .map_or("an option", |option| option.label.as_str());
                let note = decision
                    .answer
                    .as_ref()
                    .and_then(|answer| answer.get("note"))
                    .and_then(Json::as_str)
                    .map_or_else(String::new, |note| format!(" with the note \"{note}\""));
                moments.push((
                    at,
                    format!("ended-{}", decision.id),
                    format!("You answered {}: {label}{note}", decision.id),
                    None,
                ));
            }
            (DecisionStatus::Expired, _) => moments.push((
                decision.expires_at.unwrap_or(decision.created_at),
                format!("ended-{}", decision.id),
                format!("{} expired unanswered", decision.id),
                None,
            )),
            _ => {}
        }
    }
    for entry in &detail.messages {
        if let ConversationEntry::You {
            event_id, text, at, ..
        } = entry
            && show_owner(text, *at)
        {
            moments.push((
                *at,
                format!("you-{event_id}"),
                format!("You wrote:\n\n{text}"),
                Some(text.clone()),
            ));
        }
    }
    moments.extend(sending);
    if task.status.is_terminal() {
        let ended = detail
            .runs
            .iter()
            .filter_map(|run| run.run.ended_at)
            .max()
            .unwrap_or(task.created_at);
        let result = task
            .result
            .as_ref()
            .and_then(|result| result.get("summary"))
            .and_then(Json::as_str)
            .map_or_else(String::new, |summary| format!(":\n\n{summary}"));
        let status = status_label(task.status, None);
        moments.push((
            ended,
            "result".to_owned(),
            format!("{status}{result}"),
            None,
        ));
    }
    // Sort chronologically first so equal-timestamp events stay in causal
    // order (created -> runs -> reviews -> asked -> ended -> messages ->
    // sending -> result), then reverse so the newest event is on top and
    // "Created" is last.
    moments.sort_by_key(|(at, ..)| *at);
    moments
        .into_iter()
        .rev()
        .map(|(at, id, text, message)| Moment {
            id,
            time: when.moment(at),
            text,
            message,
        })
        .collect()
}
