//! A task workspace: compact header bar, scrollable primary column with docked
//! composer, and a dedicated right-hand inspector rail (collapsing to a sheet
//! on narrow windows). Tasks have no paused state in the hub, so there is no
//! Pause.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::menu::ContextMenuExt as _;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, InteractiveElementExt as _, Selectable as _,
    Sizable as _, WindowExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use threadlane_core::client::TaskDetail;
use threadlane_core::ids::{DecisionId, RepositoryId, TaskId};
use threadlane_core::model::{RunStatus, TaskStatus};
use threadlane_core::work::OutputSource;
use threadlane_desktop::{
    Consequence, DecisionKey, Destination, EmptyRegion, FoldedMilestone, LatestStep, MilestoneKind,
    Moment, ProseLimit, Queued, ReplyQuote, TASK_OUTPUTS_SHOWN, TaskControl, TaskOutcomeBanner,
    TaskOutcomeTone, When, changes, fold_repeats, milestone_summary, milestones,
    shown_task_outputs, status_label, task_details, task_goal, task_header, task_outcome_banner,
    task_usage,
};

use super::decision::{DecisionRevealTarget, PendingRevealBounds};
use super::{gap_line, menu_item};
use crate::components::{
    ProseCache, PulseDot, button, count_badge, decision_scroller, desktop_listener, icon_button,
    meta, section, status_badge, status_dot,
};
use crate::icons::AppIcon;
use crate::keyboard::DecisionScroll;
use crate::tokens::{
    BAR_HEIGHT, READING_WIDTH, SCROLLBAR_GUTTER, Status, TABULAR, TASK_DETAIL_LABEL_WIDTH,
    TASK_INSPECTOR_WIDTH, TASK_MAIN_MIN_WIDTH, TASK_TIME_LONG_WIDTH, TASK_TIME_SHORT_WIDTH,
    TITLE_LEADING, TYPE_BODY, TYPE_META, TYPE_PAGE_TITLE, TYPE_TITLE,
};
use crate::{Desktop, Screen, Tab};

/// How many milestones the live feed shows before "Load earlier".
const FEED_ROWS: usize = 12;

/// Overdraw kept measured above and below the task list viewport so smooth
/// wheel/trackpad scrolling rarely blocks on newly entering rows.
const TASK_LIST_OVERDRAW: Pixels = px(400.);

/// Initial estimated height for unmeasured rows so the scrollbar thumb reflects
/// total task length on frame 1 without measuring every off-screen row up front.
const TASK_LIST_ESTIMATED_ROW_HEIGHT: Pixels = px(64.);

#[derive(Debug, Clone, PartialEq, Eq)]
struct TaskSyncKey {
    space: String,
    task: TaskId,
    state_revision: u64,
    activity_revision: u64,
    day: i64,
    offset_minutes: i64,
    live_minute_bucket: Option<u64>,
    active_run_minute_bucket: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum TaskRowKey {
    TitleBlock {
        goal_expanded: bool,
        has_goal: bool,
        pull_count: usize,
    },
    PendingDecision {
        id: DecisionId,
        show_note: bool,
        diff_expanded: bool,
        question_expanded: bool,
        context_expanded: bool,
        would_run_expanded: bool,
    },
    WaitingBanner(String),
    StoppedBanner(bool),
    OutcomeBanner {
        heading: &'static str,
        body_len: usize,
        expanded: bool,
    },
    Outputs {
        count: usize,
        all: bool,
    },
    ActivityHeader {
        expanded: bool,
        live: bool,
        quiet: bool,
    },
    ActivityNotice(u8),
    ActivityNewest,
    ActivityRow {
        at_ms: i64,
        kind: MilestoneKind,
        text_len: usize,
    },
    ActivityError(String),
    ActivityEarlier(bool),
    TimelineHeader(bool),
    TimelineMoment {
        id: String,
        text_len: usize,
        expanded: bool,
    },
    PastDecisionsHeader,
    PastDecision {
        id: DecisionId,
        diff_expanded: bool,
        question_expanded: bool,
        context_expanded: bool,
        would_run_expanded: bool,
        note_expanded: bool,
    },
}

/// Stable row identity used to restore the visible scroll anchor when a task
/// refresh changes rows both above and below the user's current reading spot.
#[derive(Debug, Clone, PartialEq, Eq)]
enum TaskRowAnchor {
    TitleBlock,
    PendingDecision(DecisionId),
    WaitingBanner,
    StoppedBanner,
    OutcomeBanner,
    Outputs,
    ActivityHeader,
    ActivityNotice(u8),
    ActivityNewest,
    ActivityRow {
        at_ms: i64,
        kind: MilestoneKind,
        text_len: usize,
    },
    ActivityError,
    ActivityEarlier,
    TimelineHeader,
    TimelineMoment(String),
    PastDecisionsHeader,
    PastDecision(DecisionId),
}

impl TaskRowKey {
    fn anchor(&self) -> TaskRowAnchor {
        match self {
            Self::TitleBlock { .. } => TaskRowAnchor::TitleBlock,
            Self::PendingDecision { id, .. } => TaskRowAnchor::PendingDecision(*id),
            Self::WaitingBanner(_) => TaskRowAnchor::WaitingBanner,
            Self::StoppedBanner(_) => TaskRowAnchor::StoppedBanner,
            Self::OutcomeBanner { .. } => TaskRowAnchor::OutcomeBanner,
            Self::Outputs { .. } => TaskRowAnchor::Outputs,
            Self::ActivityHeader { .. } => TaskRowAnchor::ActivityHeader,
            Self::ActivityNotice(kind) => TaskRowAnchor::ActivityNotice(*kind),
            Self::ActivityNewest => TaskRowAnchor::ActivityNewest,
            Self::ActivityRow {
                at_ms,
                kind,
                text_len,
            } => TaskRowAnchor::ActivityRow {
                at_ms: *at_ms,
                kind: *kind,
                text_len: *text_len,
            },
            Self::ActivityError(_) => TaskRowAnchor::ActivityError,
            Self::ActivityEarlier(_) => TaskRowAnchor::ActivityEarlier,
            Self::TimelineHeader(_) => TaskRowAnchor::TimelineHeader,
            Self::TimelineMoment { id, .. } => TaskRowAnchor::TimelineMoment(id.clone()),
            Self::PastDecisionsHeader => TaskRowAnchor::PastDecisionsHeader,
            Self::PastDecision { id, .. } => TaskRowAnchor::PastDecision(*id),
        }
    }
}

#[derive(Clone, Copy)]
enum ActivityNoticeKind {
    Loading,
    Empty,
    NoStepsYet,
}

#[derive(Clone)]
enum TaskRow {
    TitleBlock,
    PendingDecision(usize),
    WaitingBanner(String, Status),
    StoppedBanner,
    OutcomeBanner(TaskOutcomeBanner),
    /// The task's reports and pull requests (#939): the newest few, or all.
    Outputs {
        all: bool,
    },
    ActivityHeader,
    ActivityNotice(ActivityNoticeKind),
    ActivityNewest,
    ActivityRow(usize),
    ActivityError(String),
    ActivityEarlier {
        retry: bool,
        before: Option<threadlane_core::client::ActivityCursor>,
    },
    TimelineHeader {
        empty: bool,
    },
    TimelineMoment(usize),
    PastDecisionsHeader,
    PastDecision(usize),
}

struct TaskMainSnapshot {
    space: String,
    task: TaskId,
    project: String,
    repositories: Vec<RepositoryId>,
    title: String,
    goal: Option<String>,
    archived: bool,
    when: When,
    time_width: Rems,
    live: Option<LatestStep>,
    activity_expanded: bool,
    activity_summary: Option<String>,
    feed_rows: Vec<FoldedMilestone>,
    timeline: Vec<Moment>,
    pending_decisions: Vec<Queued>,
    past_decisions: Vec<Queued>,
    outputs: Vec<threadlane_core::work::ProjectOutput>,
    rows: Vec<TaskRow>,
}

impl Default for TaskMainSnapshot {
    fn default() -> Self {
        Self {
            space: String::new(),
            task: TaskId(0),
            project: String::new(),
            repositories: Vec::new(),
            title: String::new(),
            goal: None,
            archived: false,
            when: When {
                now: threadlane_core::time::Timestamp::from_millis(0),
                offset_minutes: 0,
            },
            time_width: TASK_TIME_SHORT_WIDTH,
            live: None,
            activity_expanded: false,
            activity_summary: None,
            feed_rows: Vec::new(),
            timeline: Vec::new(),
            pending_decisions: Vec::new(),
            past_decisions: Vec::new(),
            outputs: Vec::new(),
            rows: Vec::new(),
        }
    }
}

/// Virtualized scroller for the task workspace's main column.
///
/// Owning its own `Entity` and `ListState` isolates wheel/trackpad scroll
/// notifications to this view so scrolling neither re-renders `Desktop`
/// (sidebar, header, inspector, composer) nor rebuilds off-screen rows.
pub(crate) struct TaskMainView {
    desktop: WeakEntity<Desktop>,
    list_state: ListState,
    prose_cache: Rc<RefCell<ProseCache>>,
    pending_reveal_bounds: PendingRevealBounds,
    task_key: Option<(String, TaskId)>,
    sync_key: Option<TaskSyncKey>,
    rem_size: Pixels,
    last_viewport_width: Pixels,
    initial_layout_refresh_scheduled: bool,
    row_keys: Vec<TaskRowKey>,
    snapshot: Arc<TaskMainSnapshot>,
}

fn is_scrolled(offset: ListOffset) -> bool {
    offset.item_ix != 0 || offset.offset_in_item != Pixels::ZERO
}

impl TaskMainView {
    pub(crate) fn new(desktop: WeakEntity<Desktop>) -> Self {
        Self {
            desktop,
            list_state: ListState::new(0, ListAlignment::Top, TASK_LIST_OVERDRAW),
            prose_cache: Rc::default(),
            pending_reveal_bounds: PendingRevealBounds::default(),
            task_key: None,
            sync_key: None,
            rem_size: px(16.),
            last_viewport_width: Pixels::ZERO,
            initial_layout_refresh_scheduled: false,
            row_keys: Vec::new(),
            snapshot: Arc::new(TaskMainSnapshot::default()),
        }
    }

    pub(crate) fn reset(&mut self) {
        self.task_key = None;
        self.sync_key = None;
        self.initial_layout_refresh_scheduled = false;
        self.pending_reveal_bounds.set(None);
        self.row_keys.clear();
        self.prose_cache.borrow_mut().clear();
        self.snapshot = Arc::new(TaskMainSnapshot::default());
        self.list_state.reset(0);
    }

    fn apply_sync(
        &mut self,
        sync_key: TaskSyncKey,
        row_keys: Vec<TaskRowKey>,
        snapshot: TaskMainSnapshot,
        reveal_index: Option<usize>,
    ) {
        let task_key = (sync_key.space.clone(), sync_key.task);
        if self.task_key.as_ref() != Some(&task_key) {
            self.prose_cache.borrow_mut().clear();
            self.pending_reveal_bounds.set(None);
            self.list_state
                .reset_with_uniform_height(row_keys.len(), TASK_LIST_ESTIMATED_ROW_HEIGHT);
            self.task_key = Some(task_key);
            self.row_keys = row_keys;
        } else if self.row_keys != row_keys {
            let prefix = self
                .row_keys
                .iter()
                .zip(&row_keys)
                .take_while(|(left, right)| left == right)
                .count();
            let old_tail = self.row_keys.len() - prefix;
            let new_tail = row_keys.len() - prefix;
            let suffix = self.row_keys[prefix..]
                .iter()
                .rev()
                .zip(row_keys[prefix..].iter().rev())
                .take(old_tail.min(new_tail))
                .take_while(|(left, right)| left == right)
                .count();
            let old_end = self.row_keys.len() - suffix;
            let new_end = row_keys.len() - suffix;
            // Capture the visible row's stable identity before splicing or
            // remeasuring: when one refresh adds or removes rows on both sides
            // of the current reading spot (including a net-zero count change),
            // rows inside `prefix..old_end` can shift indices and `splice`
            // would otherwise collapse the anchor to `prefix`.
            let scroll_top = self.list_state.logical_scroll_top();
            let preserved_anchor = (reveal_index.is_none()
                && is_scrolled(scroll_top)
                && scroll_top.item_ix >= prefix
                && scroll_top.item_ix < old_end)
                .then(|| {
                    self.row_keys
                        .get(scroll_top.item_ix)
                        .map(|key| (key.anchor(), scroll_top.item_ix, scroll_top.offset_in_item))
                })
                .flatten();
            if old_end == new_end {
                if prefix < old_end {
                    self.list_state.remeasure_items(prefix..old_end);
                }
            } else {
                self.list_state.splice(prefix..old_end, new_end - prefix);
            }
            if let Some((anchor, old_ix, offset_in_item)) = preserved_anchor
                && let Some((new_ix, _)) = row_keys
                    .iter()
                    .enumerate()
                    .filter(|(_, key)| key.anchor() == anchor)
                    .min_by_key(|(ix, _)| ix.abs_diff(old_ix))
                && (old_end != new_end || new_ix != old_ix)
            {
                self.list_state.scroll_to(ListOffset {
                    item_ix: new_ix,
                    offset_in_item,
                });
            }
            self.row_keys = row_keys;
        }
        self.sync_key = Some(sync_key);
        self.snapshot = Arc::new(snapshot);
        if let Some(ix) = reveal_index {
            self.list_state.scroll_to_reveal_item(ix);
        }
    }

    fn sync_from_desktop(&mut self, cx: &App) {
        let Some(desktop_entity) = self.desktop.upgrade() else {
            return;
        };
        let this = desktop_entity.read(cx);
        let Screen::Task { space, task } = &this.screen else {
            return;
        };
        let Some(detail) = this.state.task(space, *task) else {
            return;
        };
        let when = this.when();
        let sync_key = task_sync_key(
            space,
            *task,
            detail,
            &when,
            this.state.revision(),
            this.task_activity.revision(),
        );
        let reveal_part = this.scroll_to_decision.get();
        let need_reveal = reveal_part != DecisionScroll::None;
        if self.sync_key.as_ref() != Some(&sync_key) {
            let latest = task_header(detail, &when).latest;
            let (row_keys, snapshot, current_decision_row) =
                this.build_task_main_snapshot(space, *task, detail, latest, &when);
            let reveal_index = if need_reveal {
                current_decision_row
            } else {
                None
            };
            let keep_reveal = reveal_index
                .is_some_and(|ix| can_reveal_decision_part(this, &snapshot, ix, reveal_part));
            if need_reveal && !keep_reveal {
                this.scroll_to_decision.set(DecisionScroll::None);
            }
            self.apply_sync(sync_key, row_keys, snapshot, reveal_index);
        } else if need_reveal {
            let current_key = this.state.current_decision().map(DecisionKey::from);
            let reveal_index = current_key.and_then(|key| {
                self.snapshot.rows.iter().position(|row| match row {
                    TaskRow::PendingDecision(idx) => self
                        .snapshot
                        .pending_decisions
                        .get(*idx)
                        .is_some_and(|q| DecisionKey::from(q) == key),
                    _ => false,
                })
            });
            let keep_reveal = reveal_index
                .is_some_and(|ix| can_reveal_decision_part(this, &self.snapshot, ix, reveal_part));
            if !keep_reveal {
                this.scroll_to_decision.set(DecisionScroll::None);
            }
            if let Some(ix) = reveal_index {
                self.list_state.scroll_to_reveal_item(ix);
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn scroll_px_y(&self) -> f32 {
        f32::from(self.list_state.scroll_px_offset_for_scrollbar().y)
    }

    #[cfg(test)]
    pub(crate) fn max_scroll_px_y(&self) -> f32 {
        f32::from(self.list_state.max_offset_for_scrollbar().y)
    }

    #[cfg(test)]
    pub(crate) fn logical_scroll_top(&self) -> ListOffset {
        self.list_state.logical_scroll_top()
    }

    #[cfg(test)]
    pub(crate) fn viewport_bounds(&self) -> Bounds<Pixels> {
        self.list_state.viewport_bounds()
    }

    #[cfg(test)]
    pub(crate) fn rendered_row_count(&self) -> usize {
        self.snapshot.rows.len()
    }

    #[cfg(test)]
    pub(crate) fn cached_prose_count(&self) -> usize {
        self.prose_cache.borrow().len()
    }

    #[cfg(test)]
    pub(crate) fn cached_prose_entity_id(&self, id: &str) -> Option<EntityId> {
        self.prose_cache.borrow().entity_id(id)
    }

    #[cfg(test)]
    pub(crate) fn row_anchor_at(&self, ix: usize) -> Option<String> {
        self.row_keys
            .get(ix)
            .map(|key| format!("{:?}", key.anchor()))
    }
}

fn can_reveal_decision_part(
    this: &Desktop,
    snapshot: &TaskMainSnapshot,
    ix: usize,
    part: DecisionScroll,
) -> bool {
    let Some(TaskRow::PendingDecision(idx)) = snapshot.rows.get(ix) else {
        return false;
    };
    let Some(queued) = snapshot.pending_decisions.get(*idx) else {
        return false;
    };
    match part {
        DecisionScroll::None => false,
        DecisionScroll::Card => this.reveal_linked_decision.is_none(),
        DecisionScroll::Note => {
            this.state.shows_decision_note(queued)
                && this
                    .decision_inputs
                    .contains_key(&DecisionKey::from(queued))
        }
    }
}

impl Render for TaskMainView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_from_desktop(cx);
        let rem = window.rem_size();
        if rem != self.rem_size {
            self.rem_size = rem;
            self.list_state.remeasure();
        }
        let viewport_width = self.list_state.viewport_bounds().size.width;
        if !self.row_keys.is_empty() && viewport_width == Pixels::ZERO {
            // `List::prepaint` clears `size_hint` on its first layout when no
            // previous bounds exist. Schedule one local re-render after initial
            // width is recorded so unmeasured tail rows keep their height hints.
            if !self.initial_layout_refresh_scheduled {
                self.initial_layout_refresh_scheduled = true;
                let view = cx.entity().downgrade();
                window.defer(cx, move |_, cx| {
                    let _ = view.update(cx, |_, cx| cx.notify());
                });
            }
        } else if viewport_width > Pixels::ZERO && self.last_viewport_width != viewport_width {
            self.last_viewport_width = viewport_width;
            self.initial_layout_refresh_scheduled = false;
            if !self.row_keys.is_empty() {
                let scroll_top = self.list_state.logical_scroll_top();
                self.list_state
                    .reset_with_uniform_height(self.row_keys.len(), TASK_LIST_ESTIMATED_ROW_HEIGHT);
                if is_scrolled(scroll_top) {
                    self.list_state.scroll_to(scroll_top);
                }
            }
        }
        let desktop = self.desktop.clone();
        let prose_cache = Rc::clone(&self.prose_cache);
        let list_state = self.list_state.clone();
        let pending_reveal_bounds = Rc::clone(&self.pending_reveal_bounds);
        let snapshot = Arc::clone(&self.snapshot);
        div()
            .id("task")
            .relative()
            .flex_1()
            .size_full()
            .min_h_0()
            .min_w_0()
            .child(
                list(self.list_state.clone(), move |ix, _window, cx| {
                    let Some(desktop_entity) = desktop.upgrade() else {
                        return div().into_any_element();
                    };
                    let this = desktop_entity.read(cx);
                    this.render_task_virtual_row(
                        &desktop,
                        &prose_cache,
                        &list_state,
                        &pending_reveal_bounds,
                        &snapshot,
                        ix,
                        cx,
                    )
                })
                .size_full(),
            )
            .vertical_scrollbar(&self.list_state)
    }
}

/// A pull request's short name, as `owner/repo#42`, or its URL.
fn pull_request_label(url: &str) -> String {
    url.strip_prefix("https://github.com/")
        .and_then(|rest| {
            let mut parts = rest.split('/');
            let (owner, repo, kind, number) =
                (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
            (kind == "pull" && !number.is_empty()).then(|| format!("{owner}/{repo}#{number}"))
        })
        .unwrap_or_else(|| url.to_owned())
}

/// The expansion key of a task's "Show all" outputs.
fn task_outputs_key(space: &str, task: TaskId) -> String {
    format!("task-outputs-{space}-{task}")
}

fn task_sync_key(
    space: &str,
    task: TaskId,
    detail: &TaskDetail,
    when: &When,
    state_revision: u64,
    activity_revision: u64,
) -> TaskSyncKey {
    let summary = &detail.summary;
    let running = summary.task.status == TaskStatus::Running
        || (summary.task.status == TaskStatus::InReview && summary.running_since.is_some());
    let active_run_start = detail
        .runs
        .iter()
        .rfind(|row| row.run.status == RunStatus::Active)
        .map(|row| row.run.started_at);
    let live_since = running
        .then(|| {
            summary
                .latest_step
                .as_ref()
                .map(|step| step.at)
                .or(summary.running_since)
                .or(active_run_start)
        })
        .flatten();
    let day = (when.now.as_millis().div_euclid(60_000) + when.offset_minutes).div_euclid(24 * 60);
    TaskSyncKey {
        space: space.to_owned(),
        task,
        state_revision,
        activity_revision,
        day,
        offset_minutes: when.offset_minutes,
        live_minute_bucket: live_since.map(|at| when.now.saturating_since(at).as_secs() / 60),
        active_run_minute_bucket: active_run_start
            .map(|at| when.now.saturating_since(at).as_secs() / 60),
    }
}

/// Moves the right-hand inspector into a sheet when the remaining workspace
/// cannot comfortably fit both the primary column and the inspector rail.
fn task_inspector_in_sheet(
    viewport_width: Pixels,
    rem: Pixels,
    sidebar_collapsed: bool,
    sidebar_width: Pixels,
) -> bool {
    let left = if sidebar_collapsed {
        Pixels::ZERO
    } else {
        sidebar_width
    };
    let available = viewport_width - left;
    available < (TASK_MAIN_MIN_WIDTH + TASK_INSPECTOR_WIDTH).to_pixels(rem)
}

/// Picks one shared left-aligned tabular timestamp lane width for Activity and
/// Timeline rows so same-day times (`12:17`) have no artificial indent while
/// multi-day times (`Yesterday 12:17`) still fit on a single column.
fn task_timestamp_width<'a>(times: impl IntoIterator<Item = &'a str>) -> Rems {
    if times
        .into_iter()
        .any(|time| time.contains(char::is_whitespace))
    {
        TASK_TIME_LONG_WIDTH
    } else {
        TASK_TIME_SHORT_WIDTH
    }
}

/// Describes how `other` relates to `current` in the inspector's Related section.
fn related_task_relation(
    current: &TaskDetail,
    other_id: TaskId,
    other_parent: Option<TaskId>,
) -> &'static str {
    let task = &current.summary.task;
    if task.depends_on.contains(&other_id) {
        "Required by this task"
    } else if other_parent == Some(task.id) {
        "Subtask"
    } else if task.parent_task_id == Some(other_id) {
        "Parent task"
    } else {
        "Depends on this task"
    }
}

/// Semantic status tone for the Changes section's publish state line.
fn change_state_status(state: &str) -> Status {
    if state.starts_with("Pushed") {
        Status::Done
    } else if state.starts_with("Waiting on you") || state == "Pushing…" {
        Status::Waiting
    } else if state.starts_with("Not pushed:") {
        Status::Failed
    } else {
        Status::Idle
    }
}

/// Semantic status tone for the Changes section's merge-check line.
fn merge_line_status(line: &str) -> Status {
    if line.contains("Conflicts") {
        Status::Failed
    } else {
        Status::Done
    }
}

impl Desktop {
    pub(crate) fn task(
        &self,
        space: &str,
        task: TaskId,
        when: &When,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(detail) = self.state.task(space, task) else {
            return self.render_missing_task(space, task, when, cx);
        };
        let summary = &detail.summary;
        let archived = self.state.is_archived(space, &summary.project);
        let review_open = self.state.review(space, task).is_some();
        let inspector_in_sheet = task_inspector_in_sheet(
            window.viewport_size().width,
            window.rem_size(),
            self.sidebar_collapsed,
            self.sidebar_width,
        );
        let show_docked_inspector =
            !review_open && !inspector_in_sheet && !self.task_inspector_collapsed;

        let header = task_header(detail, when);
        let header_bar =
            self.render_task_header_bar(space, task, detail, header.status, inspector_in_sheet, cx);

        let composer = (!archived)
            .then(|| self.render_task_composer_dock(space, task, review_open, window, cx));

        let workspace_body = if review_open {
            let mut pending_decisions: Vec<_> = self
                .state
                .visible_decisions()
                .filter(|_| !archived)
                .cloned()
                .collect();
            pending_decisions
                .sort_by_key(|queued| (queued.decision.created_at, queued.decision.id));
            let pending_cards: Vec<_> = pending_decisions
                .iter()
                .map(|queued| {
                    self.decision_display(
                        self.state.present_decision(queued, &summary.project, when),
                        cx,
                    )
                })
                .collect();

            let mut past_decisions: Vec<_> = detail
                .decisions
                .iter()
                .filter(|decision| !self.state.is_pending(space, &decision.id.to_string()))
                .map(|decision| Queued {
                    space: space.to_owned(),
                    decision: decision.clone(),
                })
                .collect();
            past_decisions.sort_by_key(|queued| (queued.decision.created_at, queued.decision.id));
            let past_cards: Vec<_> = past_decisions
                .iter()
                .map(|queued| {
                    self.decision_display(
                        self.state.present_decision(queued, &summary.project, when),
                        cx,
                    )
                })
                .collect();

            let review_content = v_flex()
                .w_full()
                .min_w_0()
                .px_6()
                .py_5()
                .gap_6()
                .child(self.review_view(space, task, cx))
                .children(
                    (!pending_cards.is_empty())
                        .then(|| v_flex().w_full().min_w_0().gap_3().children(pending_cards)),
                )
                .children((!past_cards.is_empty()).then(|| {
                    v_flex()
                        .w_full()
                        .min_w_0()
                        .pt_5()
                        .border_t_1()
                        .border_color(cx.theme().border)
                        .gap_3()
                        .child(section("Past decisions"))
                        .children(past_cards)
                }));
            v_flex()
                .flex_1()
                .h_full()
                .min_h_0()
                .min_w_0()
                .child(decision_scroller(
                    "task",
                    review_content,
                    &self.decision_scroll,
                ))
                .children(composer)
                .into_any_element()
        } else {
            let main_column = v_flex()
                .flex_1()
                .h_full()
                .min_h_0()
                .min_w_0()
                .child(
                    self.task_main_view.clone().cached(
                        StyleRefinement::default()
                            .flex_1()
                            .size_full()
                            .min_h_0()
                            .min_w_0(),
                    ),
                )
                .children(composer);

            let inspector = show_docked_inspector.then(|| {
                let sections =
                    self.render_task_inspector_sections(space, task, detail, when, false, cx);
                v_flex()
                    .w(TASK_INSPECTOR_WIDTH)
                    .h_full()
                    .min_h_0()
                    .flex_none()
                    .border_l_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().sidebar)
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_h_0()
                            .min_w_0()
                            .child(
                                div()
                                    .id("task-inspector")
                                    .size_full()
                                    .overflow_y_scroll()
                                    .lock_scroll_axis()
                                    .track_scroll(&self.task_inspector_scroll)
                                    .child(sections.w_full().min_h_full()),
                            )
                            .vertical_scrollbar(&self.task_inspector_scroll),
                    )
            });

            h_flex()
                .flex_1()
                .w_full()
                .min_h_0()
                .min_w_0()
                .items_stretch()
                .child(main_column)
                .children(inspector)
                .into_any_element()
        };

        v_flex()
            .size_full()
            .min_h_0()
            .min_w_0()
            .child(header_bar)
            .child(workspace_body)
            .into_any_element()
    }

    fn render_missing_task(
        &self,
        space: &str,
        task: TaskId,
        when: &When,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let gap = self
            .state
            .task_gap(space, task)
            .unwrap_or(threadlane_desktop::Gap::Loading);
        let pending: Vec<_> = self
            .state
            .visible_decisions()
            .map(|queued| self.decision(queued, when, cx))
            .collect();
        let header_bar = h_flex()
            .w_full()
            .min_h(BAR_HEIGHT)
            .flex_none()
            .px_6()
            .py_2()
            .gap_3()
            .items_center()
            .border_b_1()
            .border_color(cx.theme().border)
            .children(self.sidebar_collapsed.then(|| {
                h_flex()
                    .flex_none()
                    .items_center()
                    .gap_2()
                    .child(self.collapsed_nav_strip(cx))
                    .child(div().w(px(1.)).h_4().bg(cx.theme().border))
            }))
            .child(meta(space.to_owned(), cx))
            .child(meta("/", cx))
            .child(
                div()
                    .text_size(TYPE_META)
                    .font_family(cx.theme().mono_font_family.clone())
                    .child(task.to_string()),
            );
        let content = v_flex()
            .w_full()
            .max_w(READING_WIDTH)
            .px_6()
            .py_5()
            .gap_4()
            .child(
                div()
                    .text_size(TYPE_TITLE)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(format!("{space} {task}")),
            )
            .child(gap_line(&gap, "the task", space, cx))
            .children(pending);
        v_flex()
            .size_full()
            .min_h_0()
            .min_w_0()
            .child(header_bar)
            .child(decision_scroller(
                "task",
                div().w_full().child(content),
                &self.decision_scroll,
            ))
            .into_any_element()
    }

    fn render_task_header_bar(
        &self,
        space: &str,
        task: TaskId,
        detail: &TaskDetail,
        status: &'static str,
        inspector_in_sheet: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let archived = self.state.is_archived(space, &detail.summary.project);
        let review_open = self.state.review(space, task).is_some();
        let project_name = detail.summary.project.clone();
        let project_screen = Screen::Project {
            space: space.to_owned(),
            project: project_name.clone(),
            tab: Tab::Tasks,
        };
        let stop = self
            .state
            .task_stop(space, task)
            .filter(|_| !archived)
            .map(|target| self.stop_button(space, target, format!("Stop {task}"), cx));
        let in_space = space.to_owned();
        let retry_space = space.to_owned();
        let control = match self.state.task_control(space, task) {
            _ if archived => None,
            TaskControl::Ended => None,
            TaskControl::Retry => Some(
                button("task-retry")
                    .small()
                    .outline()
                    .icon(AppIcon::RotateCcw)
                    .label("Retry")
                    .accessibility_label(format!("Retry {task}"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.retry_task(retry_space.clone(), task, cx);
                    })),
            ),
            TaskControl::Cancel | TaskControl::Confirm(_) => Some(
                button("task-cancel")
                    .small()
                    .ghost()
                    .icon(AppIcon::X)
                    .label("Cancel…")
                    .accessibility_label(format!("Cancel {task}"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.confirm_action(
                            Consequence::CancelTask(in_space.clone(), task),
                            window,
                            cx,
                        );
                    })),
            ),
        };
        // A finished task can be archived off the board, and back again.
        let task_archived = detail.summary.task.is_archived();
        let archive_space = space.to_owned();
        let archive = (detail.summary.task.status.is_terminal() && !archived).then(|| {
            button("task-archive")
                .small()
                .ghost()
                .label(if task_archived {
                    "Unarchive"
                } else {
                    "Archive"
                })
                .accessibility_label(format!(
                    "{} {task}",
                    if task_archived {
                        "Unarchive"
                    } else {
                        "Archive"
                    }
                ))
                .tooltip(if task_archived {
                    "Put it back on the board and task lists"
                } else {
                    "Take it off the board and task lists; search still finds it"
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_task_archived(archive_space.clone(), task, !task_archived, cx);
                }))
        });
        let inspector_toggle = (!review_open).then(|| {
            if inspector_in_sheet {
                let sheet_space = space.to_owned();
                button("task-inspector-sheet")
                    .small()
                    .outline()
                    .tab_stop(true)
                    .icon(AppIcon::PanelRightOpen)
                    .label("Details")
                    .accessibility_label(format!("Open details for {task}"))
                    .tooltip("Open task inspector")
                    .on_click(cx.listener(move |_, _, window, cx| {
                        let view = cx.entity().downgrade();
                        let space = sheet_space.clone();
                        window.open_sheet(cx, move |sheet, window, cx| {
                            let width = TASK_INSPECTOR_WIDTH
                                .to_pixels(window.rem_size())
                                .min(window.viewport_size().width);
                            let content = view.update(cx, |this, cx| {
                                let detail = this.state.task(&space, task)?;
                                Some(this.render_task_inspector_sections(
                                    &space,
                                    task,
                                    detail,
                                    &this.when(),
                                    true,
                                    cx,
                                ))
                            });
                            let view = view.clone();
                            sheet
                                .title(format!("{task} details"))
                                .size(width)
                                .resizable(false)
                                .children(content.ok().flatten())
                                .on_close(move |_, window, cx| {
                                    let _gone = view.update(cx, |this, cx| {
                                        if !this.keyboard_focus.contains_focused(window, cx) {
                                            this.keyboard_focus.focus(window, cx);
                                        }
                                    });
                                })
                        });
                    }))
                    .into_any_element()
            } else {
                let open = !self.task_inspector_collapsed;
                icon_button(
                    "toggle-task-inspector",
                    if open {
                        AppIcon::PanelRightClose
                    } else {
                        AppIcon::PanelRightOpen
                    },
                    if open {
                        "Hide inspector".to_owned()
                    } else {
                        "Show inspector".to_owned()
                    },
                )
                .tab_stop(true)
                .selected(open)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.task_inspector_collapsed = !this.task_inspector_collapsed;
                    cx.notify();
                }))
                .into_any_element()
            }
        });

        let breadcrumb_label = format!("{space} / {project_name}");
        let leading = h_flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap_1()
            .children(self.sidebar_collapsed.then(|| {
                h_flex()
                    .flex_none()
                    .items_center()
                    .gap_2()
                    .mr_1()
                    .child(self.collapsed_nav_strip(cx))
                    .child(div().w(px(1.)).h_4().bg(cx.theme().border))
            }))
            .child(
                button("task-project")
                    .ghost()
                    .small()
                    .px_1()
                    .min_w_0()
                    .max_w(rems(20.))
                    .tab_stop(true)
                    .text_color(cx.theme().muted_foreground)
                    .accessibility_label(format!("Open {project_name} tasks in {space}"))
                    .tooltip(format!("Open {project_name} tasks"))
                    .child(div().min_w_0().truncate().child(breadcrumb_label))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.go(project_screen.clone(), cx);
                    })),
            )
            .child(meta("/", cx).flex_none())
            .child(
                self.copyable("copy-task", task.to_string(), cx)
                    .flex_none()
                    .tab_stop(true)
                    .font_family(cx.theme().mono_font_family.clone()),
            )
            .child(
                div()
                    .flex_none()
                    .ml_1()
                    .child(status_badge(status, Status::task(status), cx)),
            )
            .children(task_archived.then(|| {
                div()
                    .flex_none()
                    .child(status_badge("Archived", Status::Idle, cx))
            }));

        let trailing = h_flex()
            .flex_none()
            .items_center()
            .gap_2()
            .children(stop)
            .children(control)
            .children(archive)
            .children(inspector_toggle);

        h_flex()
            .w_full()
            .min_h(BAR_HEIGHT)
            .flex_none()
            // When the breadcrumb button leads the bar, pl_5 + the button's px_1
            // resolves to 1.5rem (px_6), locking its label onto the main column spine.
            .when(self.sidebar_collapsed, |bar| bar.px_6())
            .when(!self.sidebar_collapsed, |bar| bar.pl_5().pr_6())
            .py_2()
            .gap_3()
            .justify_between()
            .items_center()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(leading)
            .child(trailing)
    }

    fn build_task_main_snapshot(
        &self,
        space: &str,
        task: TaskId,
        detail: &TaskDetail,
        live: Option<LatestStep>,
        when: &When,
    ) -> (Vec<TaskRowKey>, TaskMainSnapshot, Option<usize>) {
        let summary = &detail.summary;
        let archived = self.state.is_archived(space, &summary.project);
        let running = summary.task.status == TaskStatus::Running
            || (summary.task.status == TaskStatus::InReview && summary.running_since.is_some());

        let mut pending_decisions: Vec<_> = self
            .state
            .visible_decisions()
            .filter(|_| !archived)
            .cloned()
            .collect();
        pending_decisions.sort_by_key(|queued| (queued.decision.created_at, queued.decision.id));

        let mut past_decisions: Vec<_> = detail
            .decisions
            .iter()
            .filter(|decision| !self.state.is_pending(space, &decision.id.to_string()))
            .map(|decision| Queued {
                space: space.to_owned(),
                decision: decision.clone(),
            })
            .collect();
        past_decisions.sort_by_key(|queued| (queued.decision.created_at, queued.decision.id));

        let timeline = self.state.task_timeline(space, detail, when);
        let all_milestones = milestones(
            self.task_activity
                .entries
                .iter()
                .rev()
                .map(|entry| &entry.step),
        );
        let activity_summary = self
            .task_activity
            .loaded
            .then(|| milestone_summary(&all_milestones));
        let shown_feed = if live.is_some() {
            FEED_ROWS
        } else {
            all_milestones.len()
        };
        let feed_rows: Vec<FoldedMilestone> = fold_repeats(all_milestones)
            .into_iter()
            .rev()
            .take(shown_feed)
            .collect();
        let feed_times: Vec<String> = feed_rows
            .iter()
            .map(|folded| when.moment(folded.row.at))
            .collect();
        let time_width = task_timestamp_width(
            feed_times
                .iter()
                .map(String::as_str)
                .chain(timeline.iter().map(|moment| moment.time.as_str())),
        );

        let goal = task_goal(detail);
        let goal_id = format!("task-goal-{space}-{task}");
        let mut rows = Vec::new();
        let mut keys = Vec::new();

        rows.push(TaskRow::TitleBlock);
        keys.push(TaskRowKey::TitleBlock {
            goal_expanded: self.state.message_expanded(&goal_id),
            has_goal: goal.is_some(),
            pull_count: self.state.task_pulls(space, task).len(),
        });

        let current_decision = self.state.current_decision().map(DecisionKey::from);
        let mut current_decision_row = None;
        for (idx, queued) in pending_decisions.iter().enumerate() {
            let key = DecisionKey::from(queued);
            if current_decision.as_ref() == Some(&key) {
                current_decision_row = Some(rows.len());
            }
            let prefix = format!("{}-{}", key.space, key.id);
            rows.push(TaskRow::PendingDecision(idx));
            keys.push(TaskRowKey::PendingDecision {
                id: key.id,
                show_note: self.state.shows_decision_note(queued),
                diff_expanded: self.state.diff_expanded(&format!("decision-{prefix}")),
                question_expanded: self.state.message_expanded(&format!("question-{prefix}")),
                context_expanded: self.state.message_expanded(&format!("context-{prefix}")),
                would_run_expanded: self.state.message_expanded(&format!("would-run-{prefix}")),
            });
        }

        if let Some((why, label)) =
            self.state
                .task_waiting_banner(space, detail, when)
                .filter(|_| {
                    pending_decisions.is_empty() || summary.task.status != TaskStatus::WaitingOnYou
                })
        {
            let status = Status::task(label);
            keys.push(TaskRowKey::WaitingBanner(why.clone()));
            rows.push(TaskRow::WaitingBanner(why, status));
        }

        if detail.stopped && !running {
            keys.push(TaskRowKey::StoppedBanner(archived));
            rows.push(TaskRow::StoppedBanner);
        }

        if let Some(banner) = task_outcome_banner(detail) {
            let outcome_id = format!("task-outcome-{space}-{task}");
            keys.push(TaskRowKey::OutcomeBanner {
                heading: banner.heading,
                body_len: banner.body.len(),
                expanded: self.state.message_expanded(&outcome_id),
            });
            rows.push(TaskRow::OutcomeBanner(banner));
        }

        // Near the result: what the task published, and nothing when it
        // published nothing or its hub cannot tell (#939).
        let outputs = self.state.task_outputs(space, task).to_vec();
        if !outputs.is_empty() {
            let all = self.state.message_expanded(&task_outputs_key(space, task));
            keys.push(TaskRowKey::Outputs {
                count: outputs.len(),
                all,
            });
            rows.push(TaskRow::Outputs { all });
        }

        let activity_expanded = live.is_some() || self.state.activity_open(space, task);
        keys.push(TaskRowKey::ActivityHeader {
            expanded: activity_expanded,
            live: live.is_some(),
            quiet: live.as_ref().is_some_and(|step| step.quiet),
        });
        rows.push(TaskRow::ActivityHeader);

        if activity_expanded {
            let data = &self.task_activity;
            if data.loading && !data.loaded {
                keys.push(TaskRowKey::ActivityNotice(0));
                rows.push(TaskRow::ActivityNotice(ActivityNoticeKind::Loading));
            } else if data.is_empty() {
                keys.push(TaskRowKey::ActivityNotice(1));
                rows.push(TaskRow::ActivityNotice(ActivityNoticeKind::Empty));
            } else if feed_rows.is_empty() && data.error.is_none() {
                keys.push(TaskRowKey::ActivityNotice(2));
                rows.push(TaskRow::ActivityNotice(ActivityNoticeKind::NoStepsYet));
            }
            if !data.loading && data.newest.is_some() {
                keys.push(TaskRowKey::ActivityNewest);
                rows.push(TaskRow::ActivityNewest);
            }
            for (idx, folded) in feed_rows.iter().enumerate() {
                let row = &folded.row;
                keys.push(TaskRowKey::ActivityRow {
                    at_ms: row.at.as_millis(),
                    kind: row.kind,
                    text_len: row.text.len() + folded.count,
                });
                rows.push(TaskRow::ActivityRow(idx));
            }
            if let Some((_, error)) = &data.error {
                keys.push(TaskRowKey::ActivityError(error.clone()));
                rows.push(TaskRow::ActivityError(error.clone()));
            }
            if !data.loading && (data.next.is_some() || data.error.is_some()) {
                let before = data.error.as_ref().map_or(data.next, |(before, _)| *before);
                let retry = data.error.is_some();
                keys.push(TaskRowKey::ActivityEarlier(retry));
                rows.push(TaskRow::ActivityEarlier { retry, before });
            }
        }

        keys.push(TaskRowKey::TimelineHeader(timeline.is_empty()));
        rows.push(TaskRow::TimelineHeader {
            empty: timeline.is_empty(),
        });
        for (idx, moment) in timeline.iter().enumerate() {
            let id = format!("task-{space}-{task}-{}", moment.id);
            keys.push(TaskRowKey::TimelineMoment {
                id: moment.id.clone(),
                text_len: moment.text.len(),
                expanded: self.state.message_expanded(&id),
            });
            rows.push(TaskRow::TimelineMoment(idx));
        }

        if !past_decisions.is_empty() {
            keys.push(TaskRowKey::PastDecisionsHeader);
            rows.push(TaskRow::PastDecisionsHeader);
            for (idx, queued) in past_decisions.iter().enumerate() {
                let prefix = format!("{}-{}", queued.space, queued.decision.id);
                keys.push(TaskRowKey::PastDecision {
                    id: queued.decision.id,
                    diff_expanded: self.state.diff_expanded(&format!("decision-{prefix}")),
                    question_expanded: self.state.message_expanded(&format!("question-{prefix}")),
                    context_expanded: self.state.message_expanded(&format!("context-{prefix}")),
                    would_run_expanded: self.state.message_expanded(&format!("would-run-{prefix}")),
                    note_expanded: self.state.message_expanded(&format!("note-{prefix}")),
                });
                rows.push(TaskRow::PastDecision(idx));
            }
        }

        let snapshot = TaskMainSnapshot {
            space: space.to_owned(),
            task,
            project: summary.project.clone(),
            repositories: summary.task.repositories.clone(),
            title: summary.task.title.clone(),
            goal,
            archived,
            when: *when,
            time_width,
            live,
            activity_expanded,
            activity_summary,
            feed_rows,
            timeline,
            pending_decisions,
            past_decisions,
            outputs,
            rows,
        };
        (keys, snapshot, current_decision_row)
    }

    /// The task's reports and pull requests (#939): the newest
    /// [`TASK_OUTPUTS_SHOWN`], or all of them, each opening where the
    /// project-wide Outputs view opens it. Only shown when there are some.
    fn task_outputs_section(
        &self,
        desktop: &WeakEntity<Self>,
        snapshot: &TaskMainSnapshot,
        all: bool,
        cx: &App,
    ) -> Div {
        let space = snapshot.space.as_str();
        let task = snapshot.task;
        let (shown, _) = shown_task_outputs(&snapshot.outputs, all);
        let mut list = v_flex().w_full().min_w_0().gap_1();
        for output in shown {
            let link = match &output.source {
                OutputSource::Report(path) => {
                    let (s, p, path) = (space.to_owned(), snapshot.project.clone(), path.clone());
                    button(SharedString::from(format!(
                        "task-output-report-{task}-{path}"
                    )))
                    .small()
                    .ghost()
                    .tab_stop(true)
                    .icon(AppIcon::FileText)
                    .label(output.name.clone())
                    .accessibility_label(format!("Open report {}", output.name))
                    .on_click(desktop_listener(
                        desktop,
                        move |this, _, _, cx| {
                            this.go(
                                Screen::Project {
                                    space: s.clone(),
                                    project: p.clone(),
                                    tab: Tab::Memory,
                                },
                                cx,
                            );
                            this.select_memory(&s, &p, &path, cx);
                        },
                    ))
                }
                OutputSource::PullRequest(url) => {
                    let target = url.clone();
                    button(SharedString::from(format!("task-output-pr-{task}-{url}")))
                        .small()
                        .ghost()
                        .tab_stop(true)
                        .icon(AppIcon::ExternalLink)
                        .label(pull_request_label(url))
                        .tooltip(target.clone())
                        .accessibility_label(format!("Open pull request {url} in your browser"))
                        .disabled(!target.starts_with("https://"))
                        .on_click(move |_, _, cx| {
                            if target.starts_with("https://") {
                                cx.open_url(&target);
                            }
                        })
                }
                // Images are not listed on a task (#939).
                OutputSource::Attachment { .. } => continue,
            };
            list = list.child(
                h_flex()
                    .w_full()
                    .min_w_0()
                    .gap_2()
                    .items_center()
                    .child(link)
                    .child(meta(snapshot.when.moment(output.at), cx)),
            );
        }
        let key = task_outputs_key(space, task);
        let toggle = (snapshot.outputs.len() > TASK_OUTPUTS_SHOWN).then(|| {
            button("task-outputs-all")
                .small()
                .ghost()
                .tab_stop(true)
                .label(if all {
                    "Show fewer".to_owned()
                } else {
                    format!("Show all {}", snapshot.outputs.len())
                })
                .on_click(desktop_listener(desktop, move |this, _, _, cx| {
                    this.state.toggle_message(&key);
                    cx.notify();
                }))
        });
        v_flex()
            .w_full()
            .min_w_0()
            .gap_2()
            .child(section("Outputs"))
            .child(list)
            .children(toggle)
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "internal row renderer forwarding weak desktop handle, caches, list reveal target, and snapshot"
    )]
    fn render_task_virtual_row(
        &self,
        desktop: &WeakEntity<Self>,
        prose_cache: &Rc<RefCell<ProseCache>>,
        list_state: &ListState,
        pending_reveal_bounds: &PendingRevealBounds,
        snapshot: &TaskMainSnapshot,
        ix: usize,
        cx: &App,
    ) -> AnyElement {
        let Some(row) = snapshot.rows.get(ix) else {
            return div().into_any_element();
        };
        let is_first = ix == 0;
        let is_last = ix + 1 == snapshot.rows.len();
        let space = snapshot.space.as_str();
        let task = snapshot.task;

        let inner: AnyElement = match row {
            TaskRow::TitleBlock => {
                let goal = snapshot.goal.as_ref().map(|goal| {
                    div()
                        .w_full()
                        .min_w_0()
                        .text_color(cx.theme().muted_foreground)
                        .child(
                            self.prose_among_with(
                                desktop,
                                Some(prose_cache),
                                format!("task-goal-{space}-{task}"),
                                space,
                                Some(&snapshot.project),
                                Some(&snapshot.repositories),
                                goal.clone(),
                            )
                            .limit(ProseLimit::Question),
                        )
                });
                v_flex()
                    .w_full()
                    .min_w_0()
                    .gap_2()
                    .child(
                        div()
                            .w_full()
                            .min_w_0()
                            .text_size(TYPE_PAGE_TITLE)
                            .line_height(TITLE_LEADING)
                            .font_weight(FontWeight::BOLD)
                            .whitespace_normal()
                            .child(snapshot.title.clone()),
                    )
                    .children(goal)
                    .children(self.pull_strip(space, task, cx))
                    .into_any_element()
            }
            TaskRow::PendingDecision(idx) => {
                let Some(queued) = snapshot.pending_decisions.get(*idx) else {
                    return div().into_any_element();
                };
                self.decision_display_with(
                    desktop,
                    Some(prose_cache),
                    self.state
                        .present_decision(queued, &snapshot.project, &snapshot.when),
                    DecisionRevealTarget::List {
                        list_state: list_state.clone(),
                        pending_bounds: Rc::clone(pending_reveal_bounds),
                    },
                    cx,
                )
                .into_any_element()
            }
            TaskRow::WaitingBanner(why, status) => {
                let (ink, tint) = status.colors(cx.theme());
                let icon = match status {
                    Status::Waiting => AppIcon::Clock,
                    _ => AppIcon::Info,
                };
                h_flex()
                    .w_full()
                    .min_w_0()
                    .items_start()
                    .gap_2()
                    .px_3()
                    .py_2()
                    .rounded(cx.theme().radius)
                    .border_1()
                    .border_color(ink.opacity(0.30))
                    .bg(tint)
                    .child(
                        Icon::new(icon)
                            .small()
                            .text_color(ink)
                            .flex_none()
                            .mt(rems(0.125)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(TYPE_BODY)
                            .whitespace_normal()
                            .child(why.clone()),
                    )
                    .into_any_element()
            }
            TaskRow::StoppedBanner => {
                let text = if snapshot.archived {
                    "This task is stopped."
                } else {
                    "This task is stopped. Send a message below to resume it."
                };
                h_flex()
                    .w_full()
                    .min_w_0()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .py_2()
                    .rounded(cx.theme().radius)
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().muted.opacity(0.35))
                    .child(
                        Icon::new(AppIcon::Info)
                            .small()
                            .text_color(cx.theme().muted_foreground)
                            .flex_none(),
                    )
                    .child(meta(text, cx).flex_1())
                    .into_any_element()
            }
            TaskRow::OutcomeBanner(banner) => {
                let (status, icon) = match banner.tone {
                    TaskOutcomeTone::Done => (Status::Done, AppIcon::CircleCheck),
                    TaskOutcomeTone::Failed => (Status::Failed, AppIcon::CircleAlert),
                    TaskOutcomeTone::Cancelled => (Status::Idle, AppIcon::Info),
                };
                let (ink, tint) = status.colors(cx.theme());
                let retry_space = space.to_owned();
                let retry_btn = (banner.tone == TaskOutcomeTone::Failed && !snapshot.archived)
                    .then(|| {
                        button("task-banner-retry")
                            .small()
                            .outline()
                            .icon(AppIcon::RotateCcw)
                            .label("Retry")
                            .accessibility_label(format!("Retry {task}"))
                            .on_click(desktop_listener(desktop, move |this, _, _, cx| {
                                this.retry_task(retry_space.clone(), task, cx);
                            }))
                    });
                v_flex()
                    .w_full()
                    .min_w_0()
                    .gap_2()
                    .px_4()
                    .py_3()
                    .rounded(cx.theme().radius)
                    .border_1()
                    .border_color(ink.opacity(0.30))
                    .bg(tint)
                    .child(
                        h_flex()
                            .w_full()
                            .min_w_0()
                            .justify_between()
                            .items_center()
                            .gap_2()
                            .child(
                                h_flex()
                                    .min_w_0()
                                    .items_center()
                                    .gap_2()
                                    .child(Icon::new(icon).small().text_color(ink).flex_none())
                                    .child(
                                        div()
                                            .text_size(TYPE_BODY)
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(banner.heading),
                                    ),
                            )
                            .children(retry_btn),
                    )
                    .child(div().w_full().min_w_0().child(self.prose_among_with(
                        desktop,
                        Some(prose_cache),
                        format!("task-outcome-{space}-{task}"),
                        space,
                        Some(&snapshot.project),
                        Some(&snapshot.repositories),
                        banner.body.clone(),
                    )))
                    .into_any_element()
            }
            TaskRow::Outputs { all } => self
                .task_outputs_section(desktop, snapshot, *all, cx)
                .into_any_element(),
            TaskRow::ActivityHeader => {
                let heading = h_flex()
                    .w_full()
                    .min_w_0()
                    .gap_2()
                    .items_center()
                    .flex_wrap()
                    .child(section("Steps"));
                match &snapshot.live {
                    Some(latest) => {
                        let status = if latest.quiet {
                            Status::Waiting
                        } else {
                            Status::Running
                        };
                        let dot = if latest.quiet {
                            status_dot(status, cx).into_any_element()
                        } else {
                            PulseDot::new(format!("task-feed-pulse-{space}-{task}"), status)
                                .into_any_element()
                        };
                        // Where the run stands leads the page, above its steps.
                        let (ink, tint) = status.colors(cx.theme());
                        v_flex()
                            .w_full()
                            .min_w_0()
                            .gap_4()
                            .child(
                                v_flex()
                                    .w_full()
                                    .min_w_0()
                                    .gap_1()
                                    .px_4()
                                    .py_3()
                                    .rounded(cx.theme().radius)
                                    .border_1()
                                    .border_color(ink.opacity(0.30))
                                    .bg(tint)
                                    .child(
                                        meta("Where it stands", cx)
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(status.text(cx.theme())),
                                    )
                                    .child(
                                        h_flex()
                                            .w_full()
                                            .min_w_0()
                                            .gap_2()
                                            .items_center()
                                            .child(dot)
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .text_size(TYPE_BODY)
                                                    .whitespace_normal()
                                                    .child(latest.text.clone()),
                                            ),
                                    ),
                            )
                            .child(heading)
                            .into_any_element()
                    }
                    None => {
                        let in_space = space.to_owned();
                        let expanded = snapshot.activity_expanded;
                        heading
                            .children(
                                snapshot
                                    .activity_summary
                                    .as_ref()
                                    .map(|text| meta(text.clone(), cx)),
                            )
                            .child(
                                button("task-activity")
                                    .small()
                                    .ghost()
                                    .tab_stop(true)
                                    .label(if expanded { "Hide steps" } else { "Show steps" })
                                    .on_click(desktop_listener(desktop, move |this, _, _, cx| {
                                        this.state.toggle_activity(&in_space, task);
                                        cx.notify();
                                    })),
                            )
                            .into_any_element()
                    }
                }
            }
            TaskRow::ActivityNotice(notice) => {
                let text = match notice {
                    ActivityNoticeKind::Loading => "Loading activity…",
                    ActivityNoticeKind::Empty => EmptyRegion::Activity.sentence(),
                    ActivityNoticeKind::NoStepsYet => "No files or commands yet.",
                };
                meta(text, cx).into_any_element()
            }
            TaskRow::ActivityNewest => button("task-activity-newest")
                .small()
                .ghost()
                .self_start()
                .tab_stop(true)
                .label("Show newest activity")
                .on_click(desktop_listener(desktop, |this, _, _, cx| {
                    this.task_activity.show_newest();
                    cx.notify();
                }))
                .into_any_element(),
            TaskRow::ActivityRow(idx) => {
                let Some(folded) = snapshot.feed_rows.get(*idx) else {
                    return div().into_any_element();
                };
                let row = &folded.row;
                let repeats = (folded.count > 1).then(|| {
                    h_flex()
                        .flex_none()
                        .gap_1()
                        .child(count_badge(format!("×{}", folded.count), cx))
                        .child(meta(
                            format!("since {}", snapshot.when.moment(folded.first)),
                            cx,
                        ))
                });
                let mono = cx.theme().mono_font_family.clone();
                let (icon, status, verb) = match row.kind {
                    MilestoneKind::File => (AppIcon::FileText, Status::Idle, "Changed"),
                    MilestoneKind::Command => (AppIcon::ChevronRight, Status::Idle, "Ran"),
                    MilestoneKind::TestsPassed => (AppIcon::Check, Status::Done, "Tests passed"),
                    MilestoneKind::TestsFailed => (AppIcon::X, Status::Failed, "Tests failed"),
                    MilestoneKind::Failed => (AppIcon::X, Status::Failed, "Failed"),
                };
                let ink = status.colors(cx.theme()).0;
                h_flex()
                    .w_full()
                    .min_w_0()
                    .gap_3()
                    .items_center()
                    .py(rems(0.125))
                    .child(
                        div()
                            .w(snapshot.time_width)
                            .flex_none()
                            .text_left()
                            .text_size(TYPE_META)
                            .text_color(cx.theme().muted_foreground)
                            .font_features(TABULAR.clone())
                            .child(snapshot.when.moment(row.at)),
                    )
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap_2()
                            .child(
                                h_flex()
                                    .w_4()
                                    .flex_none()
                                    .justify_center()
                                    .child(Icon::new(icon).xsmall().text_color(ink)),
                            )
                            .child(meta(verb, cx).flex_none())
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(TYPE_META)
                                    .font_family(mono)
                                    .child(row.text.clone()),
                            )
                            .children(repeats),
                    )
                    .into_any_element()
            }
            TaskRow::ActivityError(error) => meta(error.clone(), cx)
                .text_color(cx.theme().danger)
                .into_any_element(),
            TaskRow::ActivityEarlier { retry, before } => {
                let in_space = space.to_owned();
                let before = *before;
                button("task-activity-earlier")
                    .small()
                    .ghost()
                    .self_start()
                    .tab_stop(true)
                    .label(if *retry {
                        "Retry"
                    } else {
                        "Load earlier activity"
                    })
                    .on_click(desktop_listener(desktop, move |this, _, _, cx| {
                        this.load_task_activity(in_space.clone(), task, before, cx);
                        cx.notify();
                    }))
                    .into_any_element()
            }
            TaskRow::TimelineHeader { empty } => v_flex()
                .w_full()
                .min_w_0()
                .pt_5()
                .border_t_1()
                .border_color(cx.theme().border)
                .gap_3()
                .child(section("Timeline"))
                .children(empty.then(|| meta(EmptyRegion::Timeline.sentence(), cx)))
                .into_any_element(),
            TaskRow::TimelineMoment(idx) => {
                let Some(moment) = snapshot.timeline.get(*idx) else {
                    return div().into_any_element();
                };
                let id = format!("task-{space}-{task}-{}", moment.id);
                let row = h_flex()
                    .w_full()
                    .min_w_0()
                    .gap_3()
                    .items_start()
                    .id(SharedString::from(id.clone()))
                    .child(
                        div()
                            .w(snapshot.time_width)
                            .flex_none()
                            .text_left()
                            // Optical 2px alignment between 12px meta timestamp and 14px body baseline.
                            .pt(rems(0.125))
                            .text_size(TYPE_META)
                            .text_color(cx.theme().muted_foreground)
                            .font_features(TABULAR.clone())
                            .child(moment.time.clone()),
                    )
                    .child(div().flex_1().min_w_0().child(self.prose_among_with(
                        desktop,
                        Some(prose_cache),
                        id,
                        space,
                        Some(&snapshot.project),
                        Some(&snapshot.repositories),
                        moment.text.clone(),
                    )));
                if let Some(text) = &moment.message {
                    let view = desktop.clone();
                    let text = text.clone();
                    let time = moment.time.clone();
                    let archived = snapshot.archived;
                    let destination = Destination::Task(space.to_owned(), snapshot.task);
                    row.context_menu(move |menu, _, _| {
                        let copy = text.clone();
                        let quote = ReplyQuote::new("You", time.clone(), text.clone());
                        let mut menu =
                            menu.item(menu_item(&view, "Copy text", move |this, _, cx| {
                                this.copy(copy.clone(), cx)
                            }));
                        if !archived && !text.trim().is_empty() {
                            let destination = destination.clone();
                            menu = menu.item(menu_item(&view, "Reply", move |this, window, cx| {
                                this.reply_to(destination.clone(), quote.clone(), window, cx)
                            }));
                        }
                        menu
                    })
                    .into_any_element()
                } else {
                    row.into_any_element()
                }
            }
            TaskRow::PastDecisionsHeader => v_flex()
                .w_full()
                .min_w_0()
                .pt_5()
                .border_t_1()
                .border_color(cx.theme().border)
                .child(section("Past decisions"))
                .into_any_element(),
            TaskRow::PastDecision(idx) => {
                let Some(queued) = snapshot.past_decisions.get(*idx) else {
                    return div().into_any_element();
                };
                self.decision_display_with(
                    desktop,
                    Some(prose_cache),
                    self.state
                        .present_decision(queued, &snapshot.project, &snapshot.when),
                    DecisionRevealTarget::None,
                    cx,
                )
                .into_any_element()
            }
        };

        let row_wrapper = div()
            .w_full()
            .pr(SCROLLBAR_GUTTER)
            .when(is_first, |el| el.pt_5())
            .when(!is_first, |el| match row {
                TaskRow::TitleBlock
                | TaskRow::PendingDecision(0)
                | TaskRow::WaitingBanner(_, _)
                | TaskRow::StoppedBanner
                | TaskRow::OutcomeBanner(_)
                | TaskRow::Outputs { .. }
                | TaskRow::ActivityHeader
                | TaskRow::TimelineHeader { .. }
                | TaskRow::PastDecisionsHeader => el.pt_6(),
                TaskRow::PendingDecision(_)
                | TaskRow::TimelineMoment(_)
                | TaskRow::PastDecision(_) => el.pt_3(),
                TaskRow::ActivityNotice(_)
                | TaskRow::ActivityNewest
                | TaskRow::ActivityRow(0)
                | TaskRow::ActivityError(_)
                | TaskRow::ActivityEarlier { .. } => el.pt_2(),
                TaskRow::ActivityRow(_) => el.pt_1(),
            })
            .when(is_last, |el| el.pb_5())
            .child(div().w_full().max_w(READING_WIDTH).px_6().child(inner));

        row_wrapper.into_any_element()
    }

    fn render_task_composer_dock(
        &self,
        space: &str,
        task: TaskId,
        full_width: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        v_flex()
            .flex_none()
            .w_full()
            .border_t_1()
            .border_color(cx.theme().border)
            .px_6()
            .pt_3()
            .pb_4()
            .child(
                v_flex()
                    .w_full()
                    .when(!full_width, |inner| inner.max_w(READING_WIDTH))
                    .gap_2()
                    .child(self.render_task_composer("Add to this task", window, cx))
                    .child(meta(self.state.task_hint(space, task), cx)),
            )
    }

    fn render_task_inspector_sections(
        &self,
        space: &str,
        task: TaskId,
        detail: &TaskDetail,
        when: &When,
        in_sheet: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let archived = self.state.is_archived(space, &detail.summary.project);
        let details = task_details(detail, when);
        let change = changes(detail);
        let publication = self.state.task_publication(space, task);
        let usage_data = task_usage(detail, when);
        let mono = cx.theme().mono_font_family.clone();

        let section_box = |first: bool, title: &'static str, cx: &App| -> Div {
            v_flex()
                .w_full()
                .min_w_0()
                .gap_3()
                .py_4()
                .when(!in_sheet, |section| section.pl_4().pr_5())
                .when(!first, |section| {
                    section.border_t_1().border_color(cx.theme().border)
                })
                .child(
                    div()
                        .text_size(TYPE_META)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(cx.theme().foreground)
                        .child(title),
                )
        };

        // 1. Details section
        let mut details_rows = v_flex()
            .w_full()
            .min_w_0()
            .gap_2()
            .child(inspector_kv_row("Agent", details.agent, false, false, cx))
            .child(inspector_kv_row(
                "Machine",
                details
                    .machine
                    .clone()
                    .unwrap_or_else(|| "Not assigned".to_owned()),
                details.machine.is_none(),
                false,
                cx,
            ))
            .child(inspector_kv_row(
                "Backend",
                details
                    .backend
                    .clone()
                    .unwrap_or_else(|| "Not started".to_owned()),
                details.backend.is_none(),
                false,
                cx,
            ))
            .children(details.model.map(|model| {
                inspector_kv_row(
                    "Model",
                    model,
                    details.model_is_default,
                    !details.model_is_default,
                    cx,
                )
            }))
            .child(inspector_kv_row(
                if details.repositories.len() > 1 {
                    "Repos"
                } else {
                    "Repo"
                },
                if details.repositories.is_empty() {
                    "None attached".to_owned()
                } else {
                    details.repositories.join(", ")
                },
                details.repositories.is_empty(),
                false,
                cx,
            ))
            .child(inspector_kv_row(
                "Requested by",
                details.requested_by,
                false,
                false,
                cx,
            ));
        if let Some(started) = details.started {
            details_rows =
                details_rows.child(inspector_kv_row("Started", started, false, false, cx));
        } else {
            details_rows = details_rows.child(inspector_kv_row(
                "Created",
                details.created,
                false,
                false,
                cx,
            ));
        }
        if let Some((label, value)) = details.duration {
            details_rows = details_rows.child(inspector_kv_row(label, value, false, false, cx));
        }
        if let Some(parent_id) = details.parent {
            let parent_screen = Screen::Task {
                space: space.to_owned(),
                task: parent_id,
            };
            details_rows = details_rows.child(
                h_flex()
                    .w_full()
                    .min_w_0()
                    .items_center()
                    .gap_3()
                    .child(inspector_key("Parent", cx))
                    .child(
                        button(SharedString::from(format!("task-parent-{parent_id}")))
                            .ghost()
                            .xsmall()
                            .px_1()
                            .font_family(mono.clone())
                            .label(parent_id.to_string())
                            .accessibility_label(format!("Open parent task {parent_id}"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if in_sheet {
                                    window.close_sheet(cx);
                                }
                                this.go(parent_screen.clone(), cx);
                            })),
                    ),
            );
        }
        if !details.playbooks.is_empty() {
            let skills_list = h_flex().flex_1().min_w_0().gap_1().flex_wrap().children(
                details.playbooks.into_iter().map(|slug| {
                    let open_space = space.to_owned();
                    let open_slug = slug.clone();
                    let label = self
                        .state
                        .space_skills(space)
                        .iter()
                        .find(|skill| skill.slug == slug)
                        .map_or_else(|| slug.clone(), |skill| skill.title.clone());
                    button(SharedString::from(format!("task-skill-{slug}")))
                        .xsmall()
                        .outline()
                        .icon(AppIcon::BookOpen)
                        .label(label)
                        .tooltip(format!(
                            "Active skill: /skill:{slug} — open in Team → Skills"
                        ))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            if in_sheet {
                                window.close_sheet(cx);
                            }
                            this.open_skill(open_space.clone(), Some(open_slug.clone()), cx);
                        }))
                }),
            );
            details_rows = details_rows.child(
                h_flex()
                    .w_full()
                    .min_w_0()
                    .items_start()
                    .gap_3()
                    .child(inspector_key("Skills", cx).pt(rems(0.125)))
                    .child(skills_list),
            );
        }
        let details_section = section_box(true, "Details", cx).child(details_rows);

        // 2. Changes section
        let branch_copy = change.branch.clone();
        let branch_row = h_flex()
            .w_full()
            .min_w_0()
            .items_center()
            .justify_between()
            .gap_2()
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap_1()
                    .child(
                        Icon::new(AppIcon::GitBranch)
                            .xsmall()
                            .text_color(cx.theme().muted_foreground)
                            .flex_none(),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(TYPE_META)
                            .font_family(mono.clone())
                            .child(change.branch.clone()),
                    ),
            )
            .child(
                icon_button(
                    "copy-branch",
                    AppIcon::Copy,
                    format!("Copy {}", change.branch),
                )
                .tab_stop(true)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.copy(branch_copy.clone(), cx);
                })),
            );

        let state_status = change_state_status(&change.state);
        let state_color = match state_status {
            Status::Idle => cx.theme().foreground,
            other => other.text(cx.theme()),
        };
        let mut changes_body = v_flex()
            .w_full()
            .min_w_0()
            .gap_2()
            .child(branch_row)
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .text_size(TYPE_META)
                    .text_color(state_color)
                    .whitespace_normal()
                    .child(change.state),
            )
            .children(publication.as_ref().map(|p| {
                let line = meta(p.line.clone(), cx).whitespace_normal();
                if p.blocked {
                    line.text_color(cx.theme().danger)
                } else {
                    line
                }
            }))
            .children(change.merge.map(|merge| {
                let ink = merge_line_status(&merge).text(cx.theme());
                div()
                    .w_full()
                    .min_w_0()
                    .text_size(TYPE_META)
                    .text_color(ink)
                    .whitespace_normal()
                    .child(merge)
            }));

        let attachable: Vec<String> = publication
            .into_iter()
            .filter(|_| !archived)
            .flat_map(|p| p.attachable)
            .collect();
        if !attachable.is_empty() {
            changes_body =
                changes_body.child(h_flex().w_full().min_w_0().gap_1().flex_wrap().children(
                    attachable.into_iter().map(|name| {
                        let in_space = space.to_owned();
                        button(SharedString::from(format!("attach-{name}")))
                            .small()
                            .outline()
                            .icon(AppIcon::Plus)
                            .label(format!("Attach {name}"))
                            .accessibility_label(format!(
                                "Attach repository {name} to {task} so its work can be published"
                            ))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.attach_repository(in_space.clone(), task, name.clone(), cx);
                            }))
                    }),
                ));
        }

        if let Some(url) = change.pull_request {
            let copy_url = url.clone();
            let open_url = url.clone();
            changes_body = changes_body.child(
                h_flex()
                    .w_full()
                    .min_w_0()
                    .items_center()
                    .justify_between()
                    .gap_1()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(TYPE_META)
                            .font_family(mono.clone())
                            .text_color(cx.theme().muted_foreground)
                            .child(url.clone()),
                    )
                    .child(
                        icon_button("copy-pull-request", AppIcon::Copy, format!("Copy {url}"))
                            .tab_stop(true)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.copy(copy_url.clone(), cx);
                            })),
                    )
                    .child(
                        button("open-pull-request")
                            .xsmall()
                            .outline()
                            .tab_stop(true)
                            .icon(AppIcon::ExternalLink)
                            .label("Open")
                            .accessibility_label("Open the pull request in your browser")
                            .on_click(move |_, _, cx| cx.open_url(&open_url)),
                    ),
            );
        }

        if !change.diffs.is_empty() || !self.state.task_pulls(space, task).is_empty() {
            let in_space = space.to_owned();
            let (insertions, deletions) = change.diffs.iter().fold((0, 0), |(i, d), diff| {
                (i + diff.insertions, d + diff.deletions)
            });
            let stats = if change.diffs.is_empty() {
                String::new()
            } else {
                format!(" (+{insertions} -{deletions})")
            };
            changes_body = changes_body.child(
                button("task-review")
                    .small()
                    .outline()
                    .self_start()
                    .tab_stop(true)
                    .icon(AppIcon::FileText)
                    .label(format!("Review changes{stats}"))
                    .accessibility_label(format!("Review {task}'s changed files full width"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if in_sheet {
                            window.close_sheet(cx);
                        }
                        this.open_review(in_space.clone(), task, cx);
                    })),
            );
        }
        let changes_section = section_box(false, "Changes", cx).child(changes_body);

        // 3. Related section
        let mut related_section = section_box(false, "Related", cx);
        if detail.related.is_empty() {
            related_section = related_section
                .child(meta(EmptyRegion::Related.sentence(), cx).whitespace_normal());
        } else {
            let mut list = v_flex().w_full().min_w_0().gap_2();
            for other in &detail.related {
                let relation =
                    related_task_relation(detail, other.task.id, other.task.parent_task_id);
                let screen = Screen::Task {
                    space: space.to_owned(),
                    task: other.task.id,
                };
                let status = status_label(other.task.status, other.task.waiting_reason.as_deref());
                let prerequisite = other.task.id;
                let is_prerequisite = detail.summary.task.depends_on.contains(&prerequisite);
                let is_ended = matches!(
                    other.task.status,
                    TaskStatus::Failed | TaskStatus::Cancelled
                );
                let editable = !archived
                    && !detail.summary.task.is_archived()
                    && matches!(
                        detail.summary.task.status,
                        TaskStatus::Queued | TaskStatus::Proposed
                    );
                let recovery_space = space.to_owned();
                let remove = (is_prerequisite && is_ended && editable).then(|| {
                    button(SharedString::from(format!(
                        "remove-prerequisite-{prerequisite}"
                    )))
                    .small()
                    .outline()
                    .self_start()
                    .tab_stop(true)
                    .label("Remove prerequisite")
                    .accessibility_label(format!("Remove prerequisite {prerequisite} from {task}"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.confirm_action(
                            Consequence::RemoveTaskDependency(
                                recovery_space.clone(),
                                task,
                                prerequisite,
                            ),
                            window,
                            cx,
                        );
                    }))
                });
                let retry_space = space.to_owned();
                let retry = (is_prerequisite
                    && !archived
                    && !other.task.is_archived()
                    && other.task.status == TaskStatus::Failed)
                    .then(|| {
                        button(SharedString::from(format!(
                            "retry-prerequisite-{prerequisite}"
                        )))
                        .small()
                        .outline()
                        .self_start()
                        .tab_stop(true)
                        .label("Retry prerequisite")
                        .accessibility_label(format!("Retry prerequisite {prerequisite}"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.retry_task(retry_space.clone(), prerequisite, cx);
                        }))
                    });
                let elapsed = threadlane_desktop::work_elapsed(other, when);
                list = list
                    .child(
                        button(SharedString::from(format!("related-{}", other.task.id)))
                            .ghost()
                            .w_full()
                            .h_auto()
                            .px_2()
                            .py_2()
                            .bg(cx.theme().muted.opacity(0.25))
                            .rounded(cx.theme().radius)
                            .tab_stop(true)
                            .accessibility_label(format!(
                                "{} {}, {status}. {relation}.",
                                other.task.id, other.task.title
                            ))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if in_sheet {
                                    window.close_sheet(cx);
                                }
                                this.go(screen.clone(), cx);
                            }))
                            .child(
                                v_flex()
                                    .w_full()
                                    .min_w_0()
                                    .items_start()
                                    .gap_1()
                                    .child(
                                        h_flex()
                                            .w_full()
                                            .min_w_0()
                                            .justify_between()
                                            .items_center()
                                            .gap_2()
                                            .child(
                                                div()
                                                    .text_size(TYPE_META)
                                                    .font_family(mono.clone())
                                                    .text_color(cx.theme().muted_foreground)
                                                    .child(other.task.id.to_string()),
                                            )
                                            .child(status_badge(status, Status::task(status), cx)),
                                    )
                                    .child(
                                        div()
                                            .w_full()
                                            .min_w_0()
                                            .text_left()
                                            .text_size(TYPE_META)
                                            .text_color(cx.theme().foreground)
                                            .whitespace_normal()
                                            .child(other.task.title.clone()),
                                    )
                                    .child(
                                        h_flex()
                                            .w_full()
                                            .min_w_0()
                                            .justify_between()
                                            .items_center()
                                            .gap_2()
                                            .child(meta(relation, cx))
                                            .children(elapsed.map(|value| {
                                                meta(value, cx).font_features(TABULAR.clone())
                                            })),
                                    ),
                            ),
                    )
                    .children(retry)
                    .children(remove);
            }
            related_section = related_section.child(list);
        }

        // 4. Usage section
        let mut usage_section = section_box(false, "Usage", cx);
        if usage_data.runs == 0 {
            usage_section = usage_section.child(meta("No runs yet.", cx));
        } else {
            let mut usage_rows = v_flex()
                .w_full()
                .min_w_0()
                .gap_2()
                .child(inspector_kv_row(
                    "Runs",
                    usage_data.runs.to_string(),
                    false,
                    false,
                    cx,
                ))
                .children(
                    usage_data
                        .total_time
                        .map(|value| inspector_kv_row("Total time", value, false, false, cx)),
                )
                .children(
                    usage_data
                        .input_tokens
                        .map(|value| inspector_kv_row("Input", value, false, false, cx)),
                )
                .children(
                    usage_data
                        .output_tokens
                        .map(|value| inspector_kv_row("Output", value, false, false, cx)),
                )
                .children(
                    usage_data
                        .cost
                        .map(|value| inspector_kv_row("Cost", value, false, false, cx)),
                );
            if let Some(note) = usage_data.note {
                usage_rows = usage_rows.child(meta(note, cx).whitespace_normal());
            }
            usage_section = usage_section.child(usage_rows);
        }

        v_flex()
            .w_full()
            .min_w_0()
            .child(details_section)
            .child(changes_section)
            .child(related_section)
            .child(usage_section)
    }
}

fn inspector_key(label: &'static str, cx: &App) -> Div {
    div()
        .w(TASK_DETAIL_LABEL_WIDTH)
        .flex_none()
        .text_size(TYPE_META)
        .text_color(cx.theme().muted_foreground)
        .child(label)
}

fn inspector_kv_row(label: &'static str, value: String, muted: bool, mono: bool, cx: &App) -> Div {
    let mut val = div()
        .flex_1()
        .min_w_0()
        .text_size(TYPE_META)
        .text_color(if muted {
            cx.theme().muted_foreground
        } else {
            cx.theme().foreground
        })
        .font_features(TABULAR.clone())
        .whitespace_normal();
    if mono {
        val = val.font_family(cx.theme().mono_font_family.clone());
    }
    h_flex()
        .w_full()
        .min_w_0()
        .items_start()
        .gap_3()
        .child(inspector_key(label, cx))
        .child(val.child(value))
}

#[cfg(test)]
pub(super) use tests::long_task_detail as composer_test_task;

#[cfg(test)]
mod tests {
    use gpui_kit::px;
    use threadlane_core::client::{TaskDetail, TaskSummary};
    use threadlane_core::ids::{AgentId, LaneId, ProjectId, TaskId};
    use threadlane_core::model::{Task, TaskOrigin, TaskStatus};
    use threadlane_core::time::Timestamp;

    use super::{
        change_state_status, merge_line_status, related_task_relation, task_inspector_in_sheet,
        task_timestamp_width,
    };
    use crate::tokens::{SIDEBAR_WIDTH, Status, TASK_TIME_LONG_WIDTH, TASK_TIME_SHORT_WIDTH};

    fn dummy_detail(
        id: i64,
        depends_on: Vec<TaskId>,
        parent_task_id: Option<TaskId>,
    ) -> TaskDetail {
        TaskDetail {
            summary: TaskSummary {
                task: Task {
                    id: TaskId(id),
                    project_id: ProjectId(1),
                    lane_id: LaneId(1),
                    agent_id: AgentId(1),
                    title: "Example".into(),
                    goal: "Example".into(),
                    repositories: Vec::new(),
                    parent_task_id,
                    depends_on,
                    origin: TaskOrigin::User,
                    status: TaskStatus::Running,
                    priority: 0,
                    created_by_call: None,
                    last_machine_id: None,
                    waiting_reason: None,
                    result: None,
                    created_at: Timestamp::from_millis(0),
                    publication_blocker: None,
                    archived_at: None,
                    playbooks: Vec::new(),
                },
                project: "app".into(),
                agent: "Lead".into(),
                machine: None,
                active_machine_id: None,
                running_since: None,
                latest_step: None,
                completed_at: None,
            },
            branch: format!("threadlane/T-{id:04}"),
            repositories: Vec::new(),
            runs: Vec::new(),
            reviews: Vec::new(),
            decisions: Vec::new(),
            related: Vec::new(),
            messages: Vec::new(),
            proposed_by: None,
            stopped: false,
            retry_after: None,
        }
    }

    #[test]
    fn inspector_docks_on_wide_windows_and_moves_to_sheet_when_narrow_or_zoomed() {
        // Default 1180px window with 220px sidebar at 16px base fits docked inspector.
        assert!(!task_inspector_in_sheet(
            px(1180.),
            px(16.),
            false,
            SIDEBAR_WIDTH
        ));
        // 1024px window with sidebar also fits (804px >= 46.5 * 16 = 744px).
        assert!(!task_inspector_in_sheet(
            px(1024.),
            px(16.),
            false,
            SIDEBAR_WIDTH
        ));
        // Narrow 900px window with sidebar moves inspector to a sheet (680px < 744px).
        assert!(task_inspector_in_sheet(
            px(900.),
            px(16.),
            false,
            SIDEBAR_WIDTH
        ));
        // Collapsing the sidebar frees enough room at 900px to dock the inspector again.
        assert!(!task_inspector_in_sheet(
            px(900.),
            px(16.),
            true,
            SIDEBAR_WIDTH
        ));
        // Minimum window width (720px) always uses the sheet even with sidebar collapsed.
        assert!(task_inspector_in_sheet(
            px(720.),
            px(16.),
            true,
            SIDEBAR_WIDTH
        ));
        // Larger base-font zoom (22px rem) switches to the sheet before crushing the main column.
        assert!(task_inspector_in_sheet(
            px(1180.),
            px(22.),
            false,
            SIDEBAR_WIDTH
        ));
    }

    #[test]
    fn timestamp_width_uses_compact_lane_for_same_day_and_expands_for_dates() {
        assert_eq!(
            task_timestamp_width(std::iter::empty()),
            TASK_TIME_SHORT_WIDTH
        );
        assert_eq!(
            task_timestamp_width(["12:16", "12:17"]),
            TASK_TIME_SHORT_WIDTH
        );
        assert_eq!(
            task_timestamp_width(["Yesterday 12:16", "12:17"]),
            TASK_TIME_LONG_WIDTH
        );
        assert_eq!(
            task_timestamp_width(["2026-11-20 09:05"]),
            TASK_TIME_LONG_WIDTH
        );
    }

    #[test]
    fn related_task_labels_distinguish_dependencies_dependents_parent_and_subtasks() {
        let detail = dummy_detail(10, vec![TaskId(2)], Some(TaskId(1)));
        assert_eq!(
            related_task_relation(&detail, TaskId(2), None),
            "Required by this task"
        );
        assert_eq!(
            related_task_relation(&detail, TaskId(1), None),
            "Parent task"
        );
        assert_eq!(
            related_task_relation(&detail, TaskId(11), Some(TaskId(10))),
            "Subtask"
        );
        assert_eq!(
            related_task_relation(&detail, TaskId(12), None),
            "Depends on this task"
        );
    }

    #[test]
    fn changes_and_merge_status_map_to_semantic_tones() {
        assert_eq!(change_state_status("Pushed"), Status::Done);
        assert_eq!(
            change_state_status("Pushed · pull request opened"),
            Status::Done
        );
        assert_eq!(
            change_state_status("Waiting on you to push (D-0012)"),
            Status::Waiting
        );
        assert_eq!(change_state_status("Pushing…"), Status::Waiting);
        assert_eq!(
            change_state_status("Not pushed: the push failed"),
            Status::Failed
        );
        assert_eq!(change_state_status("Not pushed"), Status::Idle);

        assert_eq!(
            merge_line_status("Merges cleanly into main at 1a2b3c4"),
            Status::Done
        );
        assert_eq!(
            merge_line_status("Conflicts with main: src/a.rs"),
            Status::Failed
        );
    }

    pub(crate) fn long_task_detail(running: bool) -> TaskDetail {
        use threadlane_core::client::{
            ConversationEntry, RunStep, RunSummary, RunUsage, TaskReviewActivity,
        };
        use threadlane_core::ids::{
            DecisionId, EventId, MachineId, RepositoryId, RunId, SessionId,
        };
        use threadlane_core::model::{
            BackendKind, Decision, DecisionKind, DecisionOption, DecisionStatus, Run, RunOutcome,
            RunStatus, TaskReviewVerdict,
        };
        use threadlane_core::workspace::{DiffFileStat, DiffPreview, MergeCheck, ReviewRevision};

        let base_ms = 1_795_000_000_000i64;
        let mut detail = dummy_detail(42, vec![TaskId(10)], Some(TaskId(1)));
        detail.summary.task.title = "Refactor task workspace scrolling and markdown caching".into();
        detail.summary.task.goal = "Profile the task page render path across long tasks with many runs, reviews, decisions, and activity entries. Ensure smooth 60-120Hz trackpad scrolling without layout jank, repeated markdown parsing, or per-frame full-list work. See T-0010 and #42.".into();
        detail.summary.task.status = if running {
            TaskStatus::Running
        } else {
            TaskStatus::Done
        };
        detail.summary.machine = Some("macbook-pro".into());
        detail.summary.running_since = running.then_some(Timestamp::from_millis(base_ms + 300_000));
        detail.summary.latest_step = running.then(|| RunStep {
            kind: "tool_use".into(),
            description: "Called Bash · mbx test -p threadlane-desktop".into(),
            at: Timestamp::from_millis(base_ms + 600_000),
        });
        detail.repositories = vec!["threadlane-main".into()];
        let patch = (0..120)
            .map(|i| format!("+    let line_{i} = render_task_row({i}, cx); // a1b2c3d4e5f60718293a4b5c6d7e8f9012345678\n"))
            .collect::<String>();
        let checks = vec![MergeCheck {
            repository: "threadlane-main".into(),
            branch: "main".into(),
            base: "abcdef1234567890abcdef1234567890abcdef12".into(),
            revision: Some("1234567890abcdef1234567890abcdef12345678".into()),
            conflicts: Vec::new(),
            diff: Some(DiffPreview {
                repository: "threadlane-main".into(),
                base_branch: "main".into(),
                files: vec![DiffFileStat {
                    path: "crates/threadlane-desktop/src/screens/task.rs".into(),
                    insertions: 120,
                    deletions: 40,
                    binary: false,
                }],
                insertions: 120,
                deletions: 40,
                patch,
                truncated: false,
            }),
            unchanged: false,
        }];
        detail.summary.task.result = Some(serde_json::json!({
            "summary": "Completed the scrolling overhaul for T-0042 with virtualized rows, cached projections, and isolated pulse animations.\n\n- Measured p95 frame latency before and after\n- Verified with `mbx test --workspace`\n- Checked commit `1234567890abcdef1234567890abcdef12345678`",
            "branch": "threadlane/T-0042",
            "pull_request": "https://github.com/wheregmis/threadlane/pull/42",
            "merge_checks": checks,
        }));

        for i in 1..=30i64 {
            let active = running && i == 30;
            detail.runs.push(RunSummary {
                run: Run {
                    id: RunId(i),
                    lane_id: LaneId(1),
                    session_id: SessionId(i),
                    machine_id: MachineId(1),
                    lease_epoch: i,
                    agent_id: Some(AgentId(if i % 3 == 0 { 2 } else { 1 })),
                    backend: Some(BackendKind::Claude),
                    model: Some("claude-sonnet-4".into()),
                    status: if active {
                        RunStatus::Active
                    } else {
                        RunStatus::Committed
                    },
                    outcome: (!active).then_some(RunOutcome::Sent),
                    rationale: None,
                    error: None,
                    started_at: Timestamp::from_millis(base_ms + i * 60_000),
                    ended_at: (!active)
                        .then_some(Timestamp::from_millis(base_ms + i * 60_000 + 45_000)),
                    trace_id: format!("trace-{i}"),
                    failure: None,
                },
                machine: "macbook-pro".into(),
                steps: Vec::new(),
                usage: Some(RunUsage {
                    input_tokens: Some(42_000),
                    output_tokens: Some(3_800),
                    cost_usd: Some(0.18),
                }),
                kept_work: None,
            });
        }

        for i in 1..=15i64 {
            detail.reviews.push(TaskReviewActivity {
                submission: RunId(i * 2),
                reviewer: AgentId(2),
                reviewer_name: "Reviewer".into(),
                revisions: vec![ReviewRevision {
                    repository: RepositoryId(1),
                    commit: format!("{i:040x}"),
                }],
                submitted_at: Timestamp::from_millis(base_ms + i * 110_000),
                verdict: Some(if i == 15 {
                    TaskReviewVerdict::Approved
                } else {
                    TaskReviewVerdict::ChangesRequested
                }),
                feedback: Some(format!(
                    "### Review round {i}\n\nChecked `crates/threadlane-desktop/src/screens/task.rs` at 2026-11-30T14:20:00Z for T-0042 and #42.\n\n- **Layout**: Make sure `ListState` preserves scroll position across live refreshes.\n- **Cache**: Avoid rebuilding `markdown_source_for` on every wheel event.\n\n```rust\nlet row = task_row(ix, cx);\nassert!(row.height() > px(0.));\n```\n"
                )),
                decided_at: Some(Timestamp::from_millis(base_ms + i * 110_000 + 30_000)),
            });
        }

        for i in 1..=40i64 {
            let pending = running && i == 40;
            detail.decisions.push(Decision {
                id: DecisionId(i),
                project_id: ProjectId(1),
                lane_id: LaneId(1),
                task_id: Some(TaskId(42)),
                session_id: Some(SessionId(1)),
                run_id: Some(RunId(1)),
                tool_call_id: Some(format!("call-{i}")),
                tool: if i % 4 == 0 {
                    "publish_branch".into()
                } else {
                    "resolve_review_thread".into()
                },
                arguments: serde_json::json!({ "repository": "threadlane-main" }),
                arguments_hash: format!("hash-{i}"),
                kind: DecisionKind::Approval,
                question: format!("Approve step {i} for T-0042 on branch `threadlane/T-0042`?"),
                context: format!(
                    "Decision {i} context at 2026-11-30T15:00:00Z for #42:\n- Touches `crates/threadlane-desktop/src/screens/task.rs`\n- Verified against commit `{i:040x}`"
                ),
                options: vec![
                    DecisionOption {
                        label: "Approve".into(),
                        effect: serde_json::json!({ "approve": true }),
                    },
                    DecisionOption {
                        label: "Decline".into(),
                        effect: serde_json::json!({ "approve": false }),
                    },
                ],
                recommended: Some(0),
                offers_standing_rule: false,
                status: if pending {
                    DecisionStatus::Pending
                } else {
                    DecisionStatus::Answered
                },
                answer: (!pending).then(|| {
                    serde_json::json!({
                        "option": "Approve",
                        "note": format!("Looks good for step {i}, proceed with #42."),
                        "answered_at": base_ms + i * 70_000 + 5_000,
                    })
                }),
                expires_at: None,
                created_at: Timestamp::from_millis(base_ms + i * 70_000),
                outcome: (!pending).then(|| serde_json::json!({ "performed": true })),
                proposed_by: None,
                trace_id: Some(format!("trace-dec-{i}")),
                urgent: false,
            });
        }

        for i in 1..=15i64 {
            detail.messages.push(ConversationEntry::You {
                event_id: EventId(i),
                text: format!(
                    "Follow-up note {i} on T-0042: check scrolling latency around `timeline_section` and `past_cards` (commit `{i:040x}`)."
                ),
                at: Timestamp::from_millis(base_ms + i * 95_000),
                images: Vec::new(),
            });
        }

        detail
    }

    use gpui_kit::{TestAppContext, gpui};

    #[gpui_kit::test]
    fn long_task_scrolling_is_virtualized_isolated_and_reuses_prose_cache(cx: &mut TestAppContext) {
        use std::sync::Arc;

        use gpui_kit::{
            AppContext as _, Bounds, Point, ScrollDelta, ScrollWheelEvent, TouchPhase,
            WindowBounds, WindowOptions, point, size,
        };
        use threadlane_client::{ClientCore, ClientDirs};
        use threadlane_core::client::{ActivityCursor, RunStep, TaskActivityEntry};
        use threadlane_core::ids::RunId;
        use threadlane_desktop::{AppState, TaskLoad};
        use tokio::sync::{RwLock, mpsc};

        cx.update(gpui_kit::init);
        let dir = tempfile::tempdir().expect("tempdir");
        let core = Arc::new(RwLock::new(
            ClientCore::load(ClientDirs::new(dir.path())).expect("empty client core"),
        ));
        let runtime = tokio::runtime::Runtime::new().expect("tokio runtime");
        let tokio_handle = runtime.handle().clone();

        for (label, running, expand_activity) in [
            ("done_expanded_activity", false, true),
            ("running_with_pulse", true, false),
        ] {
            let mut state = AppState::paired(["work"]);
            let detail = long_task_detail(running);
            state.apply_task(TaskLoad::loaded("work".into(), detail, Vec::new()));
            if expand_activity {
                state.toggle_activity("work", TaskId(42));
            }
            let (shown, received) = mpsc::unbounded_channel();
            let feed = crate::Feed { shown, received };
            let screen = crate::Screen::Task {
                space: "work".into(),
                task: TaskId(42),
            };
            let core_clone = Arc::clone(&core);
            let tokio_clone = tokio_handle.clone();

            let (window, view) = cx.update(|cx| {
                let (window, view) = gpui_kit::open_window(
                    WindowOptions {
                        window_bounds: Some(WindowBounds::Windowed(Bounds {
                            origin: Point::default(),
                            size: size(px(1180.), px(780.)),
                        })),
                        ..Default::default()
                    },
                    cx,
                    move |window, cx| {
                        cx.new(|cx| {
                            let mut desktop = crate::Desktop::new(
                                state,
                                core_clone,
                                tokio_clone,
                                feed,
                                Some(screen),
                                window,
                                cx,
                            );
                            let entries: Vec<TaskActivityEntry> = (1..=120i64)
                                .rev()
                                .map(|seq| TaskActivityEntry {
                                    position: ActivityCursor {
                                        run: RunId(1),
                                        seq,
                                    },
                                    step: RunStep {
                                        kind: "tool_use".into(),
                                        description: if seq % 2 == 0 {
                                            format!(
                                                "Called Edit · crates/threadlane-desktop/src/file_{seq}.rs"
                                            )
                                        } else {
                                            format!("Called Bash · cargo test --test suite_{seq}")
                                        },
                                        at: Timestamp::from_millis(1_795_000_000_000 + seq * 1_000),
                                    },
                                })
                                .collect();
                            desktop.task_activity.apply_page(None, entries, None);
                            desktop._tasks.clear();
                            desktop
                        })
                    },
                )
                .expect("open window");
                (window.downcast::<gpui_kit::base::Root>().unwrap(), view)
            });

            // Draw initial frames and settle async markdown parsing.
            let _ = cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx));
            cx.run_until_parked();
            let _ = cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx));
            cx.run_until_parked();
            let _ = cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx));

            let initial_max_scroll =
                cx.update(|cx| view.read(cx).task_main_view.read(cx).max_scroll_px_y());
            let goal_prose_before = cx.update(|cx| {
                view.read(cx)
                    .task_main_view
                    .read(cx)
                    .cached_prose_entity_id("task-goal-work-T-0042")
            });
            assert!(
                goal_prose_before.is_some(),
                "{label}: expected goal prose to be cached on initial draw"
            );
            assert!(
                initial_max_scroll > 10_000.0,
                "{label}: expected initial scroll range to include unmeasured tail, got {initial_max_scroll}"
            );

            let renders_before = cx.update(|cx| view.read(cx).render_count.get());
            for step in 0..30 {
                let _ = cx.update_window(window.into(), |_, window, cx| {
                    window.dispatch_event(
                        gpui_kit::PlatformInput::ScrollWheel(ScrollWheelEvent {
                            position: point(px(500.), px(400.)),
                            delta: ScrollDelta::Pixels(point(px(0.), px(-80.))),
                            modifiers: Default::default(),
                            touch_phase: if step == 0 {
                                TouchPhase::Started
                            } else {
                                TouchPhase::Moved
                            },
                        }),
                        cx,
                    );
                    window.draw(cx).clear(cx);
                });
            }
            let offset_after_down =
                cx.update(|cx| view.read(cx).task_main_view.read(cx).scroll_px_y());
            let cached_after_down =
                cx.update(|cx| view.read(cx).task_main_view.read(cx).cached_prose_count());

            for step in 0..30 {
                let _ = cx.update_window(window.into(), |_, window, cx| {
                    window.dispatch_event(
                        gpui_kit::PlatformInput::ScrollWheel(ScrollWheelEvent {
                            position: point(px(500.), px(400.)),
                            delta: ScrollDelta::Pixels(point(px(0.), px(80.))),
                            modifiers: Default::default(),
                            touch_phase: if step == 0 {
                                TouchPhase::Started
                            } else {
                                TouchPhase::Moved
                            },
                        }),
                        cx,
                    );
                    window.draw(cx).clear(cx);
                });
            }
            let offset_after_up =
                cx.update(|cx| view.read(cx).task_main_view.read(cx).scroll_px_y());
            let renders_after = cx.update(|cx| view.read(cx).render_count.get());
            let row_count =
                cx.update(|cx| view.read(cx).task_main_view.read(cx).rendered_row_count());
            let goal_prose_after = cx.update(|cx| {
                view.read(cx)
                    .task_main_view
                    .read(cx)
                    .cached_prose_entity_id("task-goal-work-T-0042")
            });

            // Scrolling must actually move the list down and back to the top.
            assert!(
                offset_after_down < -1000.0,
                "{label}: expected downward scroll past 1000px, got {offset_after_down}"
            );
            assert!(
                offset_after_up.abs() < 1.0,
                "{label}: expected return to top after equal upward scroll, got {offset_after_up}"
            );
            // Scrolling the isolated task list must NOT re-render the outer Desktop view.
            assert_eq!(
                renders_after, renders_before,
                "{label}: scrolling task list should not re-render Desktop"
            );
            // Revisiting a row that scrolled out of view + overdraw must reuse its
            // exact cached `TextViewState` entity rather than re-parsing Markdown.
            assert_eq!(
                goal_prose_after, goal_prose_before,
                "{label}: returning to top must reuse cached goal prose entity"
            );
            // Only rows scrolled into view + overdraw should have populated the prose cache,
            // far fewer than all prose blocks on the full task page.
            assert!(
                cached_after_down < row_count,
                "{label}: expected virtualized prose cache ({cached_after_down}) < total rows ({row_count})"
            );

            let _ = cx.update_window(window.into(), |_, window, _| window.remove_window());
        }
    }

    #[gpui_kit::test]
    fn task_main_view_incremental_updates_preserve_scroll_and_reset_on_switch(
        cx: &mut TestAppContext,
    ) {
        use std::sync::Arc;

        use gpui_kit::{
            AppContext as _, Bounds, Point, ScrollDelta, ScrollWheelEvent, TouchPhase,
            WindowBounds, WindowOptions, point, px, size,
        };
        use threadlane_client::{ClientCore, ClientDirs};
        use threadlane_core::client::{ActivityCursor, RunStep, TaskActivityEntry};
        use threadlane_core::ids::RunId;
        use threadlane_desktop::{AppState, TaskLoad};
        use tokio::sync::{RwLock, mpsc};

        cx.update(gpui_kit::init);
        let dir = tempfile::tempdir().expect("tempdir");
        let core = Arc::new(RwLock::new(
            ClientCore::load(ClientDirs::new(dir.path())).expect("empty client core"),
        ));
        let runtime = tokio::runtime::Runtime::new().expect("tokio runtime");
        let tokio_handle = runtime.handle().clone();

        let mut state = AppState::paired(["work"]);
        state.apply_task(TaskLoad::loaded(
            "work".into(),
            long_task_detail(false),
            Vec::new(),
        ));
        let mut second_detail = long_task_detail(false);
        second_detail.summary.task.id = TaskId(43);
        second_detail.summary.task.title = "Second task".into();
        state.apply_task(TaskLoad::loaded("work".into(), second_detail, Vec::new()));

        let (shown, received) = mpsc::unbounded_channel();
        let feed = crate::Feed { shown, received };
        let screen = crate::Screen::Task {
            space: "work".into(),
            task: TaskId(42),
        };

        let (window, view) = cx.update(|cx| {
            let (window, view) = gpui_kit::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(Bounds {
                        origin: Point::default(),
                        size: size(px(1180.), px(780.)),
                    })),
                    ..Default::default()
                },
                cx,
                move |window, cx| {
                    cx.new(|cx| {
                        let mut desktop = crate::Desktop::new(
                            state,
                            core,
                            tokio_handle,
                            feed,
                            Some(screen),
                            window,
                            cx,
                        );
                        let entries: Vec<TaskActivityEntry> = (1..=30i64)
                            .rev()
                            .map(|seq| TaskActivityEntry {
                                position: ActivityCursor { run: RunId(1), seq },
                                step: RunStep {
                                    kind: "tool_use".into(),
                                    description: format!("Called Edit · file_{seq}.rs"),
                                    at: Timestamp::from_millis(1_795_000_000_000 + seq * 1_000),
                                },
                            })
                            .collect();
                        desktop.task_activity.apply_page(None, entries, None);
                        desktop._tasks.clear();
                        desktop
                    })
                },
            )
            .expect("open window");
            (window.downcast::<gpui_kit::base::Root>().unwrap(), view)
        });

        let _ = cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx));
        cx.run_until_parked();
        let _ = cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx));

        for step in 0..20 {
            let _ = cx.update_window(window.into(), |_, window, cx| {
                window.dispatch_event(
                    gpui_kit::PlatformInput::ScrollWheel(ScrollWheelEvent {
                        position: point(px(500.), px(400.)),
                        delta: ScrollDelta::Pixels(point(px(0.), px(-80.))),
                        modifiers: Default::default(),
                        touch_phase: if step == 0 {
                            TouchPhase::Started
                        } else {
                            TouchPhase::Moved
                        },
                    }),
                    cx,
                );
                window.draw(cx).clear(cx);
            });
        }
        let rows_before =
            cx.update(|cx| view.read(cx).task_main_view.read(cx).rendered_row_count());
        let offset_before = cx.update(|cx| view.read(cx).task_main_view.read(cx).scroll_px_y());
        let prose_before =
            cx.update(|cx| view.read(cx).task_main_view.read(cx).cached_prose_count());
        assert!(offset_before < -800.0);
        assert!(prose_before > 0);

        // Toggling Activity splices rows incrementally without resetting scroll or clearing prose cache.
        cx.update(|cx| {
            view.update(cx, |desktop, cx| {
                desktop.state.toggle_activity("work", TaskId(42));
                cx.notify();
            });
        });
        let _ = cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx));
        let rows_after = cx.update(|cx| view.read(cx).task_main_view.read(cx).rendered_row_count());
        let offset_after = cx.update(|cx| view.read(cx).task_main_view.read(cx).scroll_px_y());
        let prose_after =
            cx.update(|cx| view.read(cx).task_main_view.read(cx).cached_prose_count());
        assert!(rows_after > rows_before);
        assert!(
            offset_after < -500.0,
            "incremental splice should keep user scrolled down, got {offset_after}"
        );
        assert!(
            prose_after >= prose_before,
            "incremental update on same task should retain prose cache"
        );

        // Switching to a different task resets scroll offset to the top and clears stale prose cache.
        cx.update(|cx| {
            view.update(cx, |desktop, cx| {
                desktop.navigate_to(
                    crate::Screen::Task {
                        space: "work".into(),
                        task: TaskId(43),
                    },
                    cx,
                );
            });
        });
        let _ = cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx));
        let offset_switched = cx.update(|cx| view.read(cx).task_main_view.read(cx).scroll_px_y());
        assert!(
            offset_switched.abs() < 1.0,
            "switching tasks must reset scroll to top, got {offset_switched}"
        );

        let _ = cx.update_window(window.into(), |_, window, _| window.remove_window());
    }

    #[gpui_kit::test]
    fn task_clock_signature_only_changes_on_minute_boundaries(cx: &mut TestAppContext) {
        use std::sync::Arc;

        use gpui_kit::{AppContext as _, WindowOptions};
        use threadlane_client::{ClientCore, ClientDirs};
        use threadlane_desktop::{AppState, TaskLoad};
        use tokio::sync::{RwLock, mpsc};

        cx.update(gpui_kit::init);
        let dir = tempfile::tempdir().expect("tempdir");
        let core = Arc::new(RwLock::new(
            ClientCore::load(ClientDirs::new(dir.path())).expect("empty client core"),
        ));
        let runtime = tokio::runtime::Runtime::new().expect("tokio runtime");
        let tokio_handle = runtime.handle().clone();

        let mut state = AppState::paired(["work"]);
        state.apply_task(TaskLoad::loaded(
            "work".into(),
            long_task_detail(true),
            Vec::new(),
        ));
        let mut done_detail = long_task_detail(false);
        done_detail.summary.task.id = TaskId(43);
        state.apply_task(TaskLoad::loaded("work".into(), done_detail, Vec::new()));

        let (shown, received) = mpsc::unbounded_channel();
        let feed = crate::Feed { shown, received };
        let (window, view) = cx.update(|cx| {
            let (window, view) =
                gpui_kit::open_window(WindowOptions::default(), cx, move |window, cx| {
                    cx.new(|cx| {
                        let mut desktop =
                            crate::Desktop::new(state, core, tokio_handle, feed, None, window, cx);
                        desktop._tasks.clear();
                        desktop
                    })
                })
                .expect("open window");
            (window.downcast::<gpui_kit::base::Root>().unwrap(), view)
        });

        // `running_since` is at :00 and `latest_step.at` is at :45; pick :46 so
        // +1s and +10s stay in the same minute bucket for both timestamps.
        let base_ms = 1_795_003_646_000i64;
        cx.update(|cx| {
            let desktop = view.read(cx);
            // Running task: stable across intra-minute ticks, changes once a minute rolls over.
            let s0 =
                desktop.task_clock_signature("work", TaskId(42), Timestamp::from_millis(base_ms));
            let s1 = desktop.task_clock_signature(
                "work",
                TaskId(42),
                Timestamp::from_millis(base_ms + 1_000),
            );
            let s2 = desktop.task_clock_signature(
                "work",
                TaskId(42),
                Timestamp::from_millis(base_ms + 10_000),
            );
            let s_next_min = desktop.task_clock_signature(
                "work",
                TaskId(42),
                Timestamp::from_millis(base_ms + 60_000),
            );
            assert_eq!(s0, s1);
            assert_eq!(s0, s2);
            assert_ne!(s0, s_next_min);

            // Completed task: no live running timers, so signature stays identical across minutes.
            let d0 =
                desktop.task_clock_signature("work", TaskId(43), Timestamp::from_millis(base_ms));
            let d1 = desktop.task_clock_signature(
                "work",
                TaskId(43),
                Timestamp::from_millis(base_ms + 120_000),
            );
            assert_eq!(d0, d1);
        });

        let _ = cx.update_window(window.into(), |_, window, _| window.remove_window());
    }

    #[gpui_kit::test]
    fn task_refresh_adding_outcome_and_result_preserves_visible_timeline_row(
        cx: &mut TestAppContext,
    ) {
        use std::sync::Arc;

        use gpui_kit::{
            AppContext as _, Bounds, Point, ScrollDelta, ScrollWheelEvent, TouchPhase,
            WindowBounds, WindowOptions, point, px, size,
        };
        use threadlane_client::{ClientCore, ClientDirs};
        use threadlane_desktop::{AppState, TaskLoad};
        use tokio::sync::{RwLock, mpsc};

        cx.update(gpui_kit::init);
        let dir = tempfile::tempdir().expect("tempdir");
        let core = Arc::new(RwLock::new(
            ClientCore::load(ClientDirs::new(dir.path())).expect("empty client core"),
        ));
        let runtime = tokio::runtime::Runtime::new().expect("tokio runtime");
        let tokio_handle = runtime.handle().clone();

        // Start with a running task (no outcome banner and no final result moment).
        let mut running_detail = long_task_detail(true);
        running_detail.summary.task.result = None;
        let mut completed_detail = running_detail.clone();
        completed_detail.summary.task.status = TaskStatus::Done;
        completed_detail.summary.running_since = None;
        completed_detail.summary.latest_step = None;
        completed_detail.summary.task.result = Some(serde_json::json!({
            "summary": "Finished all checks and pushed the final revision.",
        }));

        let mut state = AppState::paired(["work"]);
        state.apply_task(TaskLoad::loaded("work".into(), running_detail, Vec::new()));

        let (shown, received) = mpsc::unbounded_channel();
        let feed = crate::Feed { shown, received };
        let screen = crate::Screen::Task {
            space: "work".into(),
            task: TaskId(42),
        };

        let (window, view) = cx.update(|cx| {
            let (window, view) = gpui_kit::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(Bounds {
                        origin: Point::default(),
                        size: size(px(1180.), px(780.)),
                    })),
                    ..Default::default()
                },
                cx,
                move |window, cx| {
                    cx.new(|cx| {
                        let mut desktop = crate::Desktop::new(
                            state,
                            core,
                            tokio_handle,
                            feed,
                            Some(screen),
                            window,
                            cx,
                        );
                        desktop._tasks.clear();
                        desktop
                    })
                },
            )
            .expect("open window");
            (window.downcast::<gpui_kit::base::Root>().unwrap(), view)
        });

        let _ = cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx));
        cx.run_until_parked();
        let _ = cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx));

        // Scroll down into the middle of the timeline.
        for step in 0..25 {
            let _ = cx.update_window(window.into(), |_, window, cx| {
                window.dispatch_event(
                    gpui_kit::PlatformInput::ScrollWheel(ScrollWheelEvent {
                        position: point(px(500.), px(400.)),
                        delta: ScrollDelta::Pixels(point(px(0.), px(-80.))),
                        modifiers: Default::default(),
                        touch_phase: if step == 0 {
                            TouchPhase::Started
                        } else {
                            TouchPhase::Moved
                        },
                    }),
                    cx,
                );
                window.draw(cx).clear(cx);
            });
        }

        let (scroll_before, anchor_before) = cx.update(|cx| {
            let main = view.read(cx).task_main_view.read(cx);
            let top = main.logical_scroll_top();
            (top, main.row_anchor_at(top.item_ix))
        });
        assert!(
            anchor_before
                .as_deref()
                .is_some_and(|a| a.starts_with("TimelineMoment(")),
            "expected to be scrolled into a timeline moment, got {anchor_before:?} at {scroll_before:?}"
        );

        // Complete the task in one refresh: adds OutcomeBanner above the timeline
        // AND prepends the final result moment to the top of the timeline.
        cx.update(|cx| {
            view.update(cx, |desktop, cx| {
                desktop.state.apply_task(TaskLoad::loaded(
                    "work".into(),
                    completed_detail,
                    Vec::new(),
                ));
                cx.notify();
            });
        });
        let _ = cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx));

        let (scroll_after, anchor_after) = cx.update(|cx| {
            let main = view.read(cx).task_main_view.read(cx);
            let top = main.logical_scroll_top();
            (top, main.row_anchor_at(top.item_ix))
        });
        assert_eq!(
            anchor_after, anchor_before,
            "completing task must keep the user on the same timeline row instead of jumping to OutcomeBanner"
        );
        assert_eq!(
            scroll_after.offset_in_item, scroll_before.offset_in_item,
            "pixel offset inside the preserved row must stay intact"
        );

        let _ = cx.update_window(window.into(), |_, window, _| window.remove_window());
    }

    #[gpui_kit::test]
    fn tall_task_decision_reply_reveals_note_field_in_viewport(cx: &mut TestAppContext) {
        use std::sync::Arc;

        use gpui_kit::{
            AppContext as _, Bounds, Point, ScrollDelta, ScrollWheelEvent, TouchPhase,
            WindowBounds, WindowOptions, point, px, size,
        };
        use threadlane_client::{ClientCore, ClientDirs};
        use threadlane_core::ids::DecisionId;
        use threadlane_core::model::{DecisionOption, DecisionStatus};
        use threadlane_desktop::{AppState, DecisionCommand, DecisionKey, Refresh, TaskLoad};
        use tokio::sync::{RwLock, mpsc};

        use crate::keyboard::DecisionScroll;

        cx.update(gpui_kit::init);
        let dir = tempfile::tempdir().expect("tempdir");
        let core = Arc::new(RwLock::new(
            ClientCore::load(ClientDirs::new(dir.path())).expect("empty client core"),
        ));
        let runtime = tokio::runtime::Runtime::new().expect("tokio runtime");
        let tokio_handle = runtime.handle().clone();

        let mut detail = long_task_detail(false);
        detail.summary.task.status = TaskStatus::WaitingOnYou;
        let decision_id = DecisionId(900);
        // Build a tall pending decision card whose bottom note field sits well
        // below a 620px window height when the top of the card is at y = 0.
        let mut tall_decision = detail.decisions[0].clone();
        tall_decision.id = decision_id;
        tall_decision.status = DecisionStatus::Pending;
        tall_decision.answer = None;
        tall_decision.question =
            "Which rollout strategy should we pick for the tall decision card?".into();
        tall_decision.options = (1..=16)
            .map(|i| DecisionOption {
                label: format!(
                    "Option {i}: keep task-page scroll performance isolated while verifying decision layout"
                ),
                effect: serde_json::json!({ "option": i }),
            })
            .collect();
        detail.decisions.push(tall_decision.clone());

        let mut state = AppState::paired(["work"]);
        state.apply_partial(Refresh::with_decisions("work", vec![tall_decision]));
        state.apply_task(TaskLoad::loaded("work".into(), detail, Vec::new()));

        let (shown, received) = mpsc::unbounded_channel();
        let feed = crate::Feed { shown, received };
        let screen = crate::Screen::Task {
            space: "work".into(),
            task: TaskId(42),
        };

        let (window, view) = cx.update(|cx| {
            let (window, view) = gpui_kit::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(Bounds {
                        origin: Point::default(),
                        size: size(px(1180.), px(620.)),
                    })),
                    ..Default::default()
                },
                cx,
                move |window, cx| {
                    cx.new(|cx| {
                        let mut desktop = crate::Desktop::new(
                            state,
                            core,
                            tokio_handle,
                            feed,
                            Some(screen),
                            window,
                            cx,
                        );
                        desktop._tasks.clear();
                        desktop
                    })
                },
            )
            .expect("open window");
            (window.downcast::<gpui_kit::base::Root>().unwrap(), view)
        });

        for _ in 0..3 {
            let _ = cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx));
            cx.run_until_parked();
        }

        let viewport_height = f32::from(cx.update(|cx| {
            view.read(cx)
                .task_main_view
                .read(cx)
                .viewport_bounds()
                .size
                .height
        }));
        let top_before_reply = cx.update(|cx| view.read(cx).task_main_view.read(cx).scroll_px_y());

        // Trigger Reply on the tall pending decision. The note field sits at the
        // bottom of the card (below the viewport), so the task list must scroll
        // down to reveal it and then clear `scroll_to_decision`.
        let _ = cx.update_window(window.into(), |_, window, cx| {
            view.update(cx, |desktop, cx| {
                desktop.decision_shortcut(DecisionCommand::Reply, window, cx);
            });
        });
        for _ in 0..3 {
            let _ = cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx));
            cx.run_until_parked();
        }

        let (after_reply_y, scroll_req_after_reply, pending_count, has_input, pending_bounds) = cx
            .update(|cx| {
                let desktop = view.read(cx);
                let main = desktop.task_main_view.read(cx);
                (
                    main.scroll_px_y(),
                    desktop.scroll_to_decision.get(),
                    main.snapshot.pending_decisions.len(),
                    desktop.decision_inputs.contains_key(&DecisionKey {
                        space: "work".into(),
                        id: decision_id,
                    }),
                    main.pending_reveal_bounds.get(),
                )
            });
        assert_eq!(
            scroll_req_after_reply,
            DecisionScroll::None,
            "note reveal must settle and clear scroll_to_decision (pending_count={pending_count}, has_input={has_input}, pending_bounds={pending_bounds:?}, after_reply_y={after_reply_y})"
        );
        assert!(
            after_reply_y < top_before_reply - 100.0,
            "Reply on a tall decision (viewport {viewport_height}px) must scroll down to reveal the note field; before={top_before_reply}, after={after_reply_y}"
        );

        // Scroll far below the decision card, then trigger Reply again: the list
        // must bring the off-screen row back AND still reveal its note field
        // rather than stopping at the top of the tall card.
        for step in 0..25 {
            let _ = cx.update_window(window.into(), |_, window, cx| {
                window.dispatch_event(
                    gpui_kit::PlatformInput::ScrollWheel(ScrollWheelEvent {
                        position: point(px(500.), px(300.)),
                        delta: ScrollDelta::Pixels(point(px(0.), px(-80.))),
                        modifiers: Default::default(),
                        touch_phase: if step == 0 {
                            TouchPhase::Started
                        } else {
                            TouchPhase::Moved
                        },
                    }),
                    cx,
                );
                window.draw(cx).clear(cx);
            });
        }
        let scrolled_away_y = cx.update(|cx| view.read(cx).task_main_view.read(cx).scroll_px_y());
        assert!(scrolled_away_y < after_reply_y - 500.0);

        let _ = cx.update_window(window.into(), |_, window, cx| {
            view.update(cx, |desktop, cx| {
                let key = DecisionKey {
                    space: "work".into(),
                    id: decision_id,
                };
                desktop.focus_decision_note(&key, window, cx);
            });
        });
        for _ in 0..3 {
            let _ = cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx));
            cx.run_until_parked();
        }
        let (re_revealed_y, scroll_req_after_second) = cx.update(|cx| {
            let desktop = view.read(cx);
            (
                desktop.task_main_view.read(cx).scroll_px_y(),
                desktop.scroll_to_decision.get(),
            )
        });
        assert_eq!(scroll_req_after_second, DecisionScroll::None);
        assert!(
            (re_revealed_y - after_reply_y).abs() < 40.0,
            "re-revealing note from far below should land near the note field ({after_reply_y}), got {re_revealed_y}"
        );

        let _ = cx.update_window(window.into(), |_, window, _| window.remove_window());
    }

    #[gpui_kit::test]
    fn task_timeline_renders_newest_first_and_created_last(cx: &mut TestAppContext) {
        use std::sync::Arc;

        use gpui_kit::{AppContext as _, Bounds, Point, WindowBounds, WindowOptions, px, size};
        use threadlane_client::{ClientCore, ClientDirs};
        use threadlane_desktop::{AppState, TaskLoad};
        use tokio::sync::{RwLock, mpsc};

        use super::TaskRowKey;

        cx.update(gpui_kit::init);
        let dir = tempfile::tempdir().expect("tempdir");
        let core = Arc::new(RwLock::new(
            ClientCore::load(ClientDirs::new(dir.path())).expect("empty client core"),
        ));
        let runtime = tokio::runtime::Runtime::new().expect("tokio runtime");
        let tokio_handle = runtime.handle().clone();

        let mut state = AppState::paired(["work"]);
        state.apply_task(TaskLoad::loaded(
            "work".into(),
            long_task_detail(false),
            Vec::new(),
        ));
        let (shown, received) = mpsc::unbounded_channel();
        let feed = crate::Feed { shown, received };
        let screen = crate::Screen::Task {
            space: "work".into(),
            task: TaskId(42),
        };

        let (window, view) = cx.update(|cx| {
            let (window, view) = gpui_kit::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(Bounds {
                        origin: Point::default(),
                        size: size(px(1180.), px(780.)),
                    })),
                    ..Default::default()
                },
                cx,
                move |window, cx| {
                    cx.new(|cx| {
                        let mut desktop = crate::Desktop::new(
                            state,
                            core,
                            tokio_handle,
                            feed,
                            Some(screen),
                            window,
                            cx,
                        );
                        desktop._tasks.clear();
                        desktop
                    })
                },
            )
            .expect("open window");
            (window.downcast::<gpui_kit::base::Root>().unwrap(), view)
        });

        let _ = cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx));
        cx.run_until_parked();
        let _ = cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx));

        cx.update(|cx| {
            let main = view.read(cx).task_main_view.read(cx);
            let header_ix = main
                .row_keys
                .iter()
                .position(|key| matches!(key, TaskRowKey::TimelineHeader(false)))
                .expect("timeline header");
            let moment_ids: Vec<&str> = main.row_keys[header_ix + 1..]
                .iter()
                .map_while(|key| match key {
                    TaskRowKey::TimelineMoment { id, .. } => Some(id.as_str()),
                    _ => None,
                })
                .collect();
            assert!(
                moment_ids.len() > 20,
                "expected long task timeline, got {}",
                moment_ids.len()
            );
            assert_eq!(
                moment_ids.first().copied(),
                Some("ended-D-0040"),
                "newest event must sit directly under Timeline header"
            );
            assert_eq!(
                moment_ids.last().copied(),
                Some("created"),
                "Created must sit last in the Timeline"
            );
            assert!(
                moment_ids.iter().position(|id| *id == "run-30")
                    < moment_ids.iter().position(|id| *id == "run-1"),
                "newer runs must appear above older runs"
            );
            assert_eq!(
                main.snapshot.timeline.last().map(|m| m.id.as_str()),
                Some("created")
            );
        });

        let _ = cx.update_window(window.into(), |_, window, _| window.remove_window());
    }

    #[gpui_kit::test]
    fn task_timeline_live_events_appear_at_top_without_jumping_scroll(cx: &mut TestAppContext) {
        use std::sync::Arc;

        use gpui_kit::{
            AppContext as _, Bounds, Point, ScrollDelta, ScrollWheelEvent, TouchPhase,
            WindowBounds, WindowOptions, point, px, size,
        };
        use threadlane_client::{ClientCore, ClientDirs};
        use threadlane_core::client::ConversationEntry;
        use threadlane_core::ids::{DecisionId, EventId};
        use threadlane_core::model::DecisionStatus;
        use threadlane_desktop::{AppState, TaskLoad};
        use tokio::sync::{RwLock, mpsc};

        use super::TaskRowKey;

        cx.update(gpui_kit::init);
        let dir = tempfile::tempdir().expect("tempdir");
        let core = Arc::new(RwLock::new(
            ClientCore::load(ClientDirs::new(dir.path())).expect("empty client core"),
        ));
        let runtime = tokio::runtime::Runtime::new().expect("tokio runtime");
        let tokio_handle = runtime.handle().clone();

        let base_ms = 1_795_000_000_000i64;
        let mut detail = long_task_detail(false);
        detail.summary.task.status = TaskStatus::WaitingOnYou;
        detail.summary.task.waiting_reason = Some("Waiting for follow-up".into());
        detail.summary.task.result = None;
        detail.stopped = true;

        let mut state = AppState::paired(["work"]);
        state.apply_task(TaskLoad::loaded("work".into(), detail.clone(), Vec::new()));

        let (shown, received) = mpsc::unbounded_channel();
        let feed = crate::Feed { shown, received };
        let screen = crate::Screen::Task {
            space: "work".into(),
            task: TaskId(42),
        };

        let (window, view) = cx.update(|cx| {
            let (window, view) = gpui_kit::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(Bounds {
                        origin: Point::default(),
                        size: size(px(1180.), px(780.)),
                    })),
                    ..Default::default()
                },
                cx,
                move |window, cx| {
                    cx.new(|cx| {
                        let mut desktop = crate::Desktop::new(
                            state,
                            core,
                            tokio_handle,
                            feed,
                            Some(screen),
                            window,
                            cx,
                        );
                        desktop._tasks.clear();
                        desktop
                    })
                },
            )
            .expect("open window");
            (window.downcast::<gpui_kit::base::Root>().unwrap(), view)
        });

        let draw = |cx: &mut TestAppContext| {
            let _ = cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx));
            cx.run_until_parked();
            let _ = cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx));
        };
        draw(cx);

        // 1. At the top of the page, a new live event prepends to Timeline and stays at top.
        detail.messages.push(ConversationEntry::You {
            event_id: EventId(901),
            text: "Latest live update while viewing the top.".into(),
            at: Timestamp::from_millis(base_ms + 5_000_000),
            images: Vec::new(),
        });
        cx.update(|cx| {
            view.update(cx, |desktop, cx| {
                desktop.state.apply_task(TaskLoad::loaded(
                    "work".into(),
                    detail.clone(),
                    Vec::new(),
                ));
                cx.notify();
            });
        });
        draw(cx);

        cx.update(|cx| {
            let main = view.read(cx).task_main_view.read(cx);
            assert!(
                main.scroll_px_y().abs() < 1.0,
                "live event at top should keep viewport at top, got {}",
                main.scroll_px_y()
            );
            let header_ix = main
                .row_keys
                .iter()
                .position(|key| matches!(key, TaskRowKey::TimelineHeader(false)))
                .expect("timeline header");
            assert!(
                matches!(
                    main.row_keys.get(header_ix + 1),
                    Some(TaskRowKey::TimelineMoment { id, .. }) if id == "you-901"
                ),
                "expected new live event at top of timeline, got {:?}",
                main.row_keys.get(header_ix + 1)
            );
        });

        // 2. Scroll down into the Timeline, then prepend another live event:
        //    the new event appears at top while the visible row stays pinned.
        for step in 0..25 {
            let _ = cx.update_window(window.into(), |_, window, cx| {
                window.dispatch_event(
                    gpui_kit::PlatformInput::ScrollWheel(ScrollWheelEvent {
                        position: point(px(500.), px(400.)),
                        delta: ScrollDelta::Pixels(point(px(0.), px(-80.))),
                        modifiers: Default::default(),
                        touch_phase: if step == 0 {
                            TouchPhase::Started
                        } else {
                            TouchPhase::Moved
                        },
                    }),
                    cx,
                );
                window.draw(cx).clear(cx);
            });
        }

        let (scroll_before, anchor_before) = cx.update(|cx| {
            let main = view.read(cx).task_main_view.read(cx);
            let top = main.logical_scroll_top();
            (top, main.row_anchor_at(top.item_ix))
        });
        assert!(
            anchor_before
                .as_deref()
                .is_some_and(|a| a.starts_with("TimelineMoment(")),
            "expected scrolled anchor in Timeline, got {anchor_before:?}"
        );

        detail.messages.push(ConversationEntry::You {
            event_id: EventId(902),
            text: "Second live update while scrolled into older history.".into(),
            at: Timestamp::from_millis(base_ms + 5_100_000),
            images: Vec::new(),
        });
        cx.update(|cx| {
            view.update(cx, |desktop, cx| {
                desktop.state.apply_task(TaskLoad::loaded(
                    "work".into(),
                    detail.clone(),
                    Vec::new(),
                ));
                cx.notify();
            });
        });
        let _ = cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx));

        let (scroll_after, anchor_after, first_moment) = cx.update(|cx| {
            let main = view.read(cx).task_main_view.read(cx);
            let top = main.logical_scroll_top();
            let header_ix = main
                .row_keys
                .iter()
                .position(|key| matches!(key, TaskRowKey::TimelineHeader(false)))
                .expect("timeline header");
            let first = match main.row_keys.get(header_ix + 1) {
                Some(TaskRowKey::TimelineMoment { id, .. }) => Some(id.clone()),
                _ => None,
            };
            (top, main.row_anchor_at(top.item_ix), first)
        });
        assert_eq!(first_moment.as_deref(), Some("you-902"));
        assert_eq!(
            anchor_after, anchor_before,
            "prepending live Timeline event must not jump the visible Timeline row"
        );
        assert_eq!(scroll_after.item_ix, scroll_before.item_ix + 1);
        assert_eq!(scroll_after.offset_in_item, scroll_before.offset_in_item);

        // 3. Net-zero row count delta with shifted rows on both sides of the visible row:
        //    remove WaitingBanner and StoppedBanner above (-2) while adding an auto-allowed
        //    decision (+1 TimelineMoment above, +1 PastDecision below) => total delta 0,
        //    visible Timeline row shifted up by 1 and must stay pinned.
        let rows_before_zero_delta =
            cx.update(|cx| view.read(cx).task_main_view.read(cx).rendered_row_count());
        detail.stopped = false;
        detail.summary.task.status = TaskStatus::InReview;
        detail.summary.task.waiting_reason = None;
        let mut auto_decision = detail.decisions[0].clone();
        auto_decision.id = DecisionId(903);
        auto_decision.status = DecisionStatus::Answered;
        auto_decision.created_at = Timestamp::from_millis(base_ms + 5_200_000);
        auto_decision.answer = Some(serde_json::json!({ "by_default": true }));
        detail.decisions.push(auto_decision);
        cx.update(|cx| {
            view.update(cx, |desktop, cx| {
                desktop.state.apply_task(TaskLoad::loaded(
                    "work".into(),
                    detail.clone(),
                    Vec::new(),
                ));
                cx.notify();
            });
        });
        let _ = cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx));

        let (rows_after_zero_delta, scroll_zero, anchor_zero) = cx.update(|cx| {
            let main = view.read(cx).task_main_view.read(cx);
            let top = main.logical_scroll_top();
            (
                main.rendered_row_count(),
                top,
                main.row_anchor_at(top.item_ix),
            )
        });
        assert_eq!(rows_after_zero_delta, rows_before_zero_delta);
        assert_eq!(
            anchor_zero, anchor_after,
            "net-zero row count refresh must preserve the visible Timeline row"
        );
        assert_eq!(scroll_zero.item_ix, scroll_after.item_ix - 1);
        assert_eq!(scroll_zero.offset_in_item, scroll_after.offset_in_item);

        let _ = cx.update_window(window.into(), |_, window, _| window.remove_window());
    }

    #[gpui_kit::test]
    fn task_steps_load_earlier_keeps_scroll_stable_and_timeline_newest_first(
        cx: &mut TestAppContext,
    ) {
        use std::sync::Arc;

        use gpui_kit::{
            AppContext as _, Bounds, Point, ScrollDelta, ScrollWheelEvent, TouchPhase,
            WindowBounds, WindowOptions, point, px, size,
        };
        use threadlane_client::{ClientCore, ClientDirs};
        use threadlane_core::client::{ActivityCursor, RunStep, TaskActivityEntry};
        use threadlane_core::ids::RunId;
        use threadlane_desktop::{AppState, TaskLoad};
        use tokio::sync::{RwLock, mpsc};

        use super::TaskRowKey;

        cx.update(gpui_kit::init);
        let dir = tempfile::tempdir().expect("tempdir");
        let core = Arc::new(RwLock::new(
            ClientCore::load(ClientDirs::new(dir.path())).expect("empty client core"),
        ));
        let runtime = tokio::runtime::Runtime::new().expect("tokio runtime");
        let tokio_handle = runtime.handle().clone();

        let make_entries = |from: i64, to: i64| -> Vec<TaskActivityEntry> {
            (from..=to)
                .rev()
                .map(|seq| TaskActivityEntry {
                    position: ActivityCursor { run: RunId(1), seq },
                    step: RunStep {
                        kind: "tool_use".into(),
                        description: format!("Called Edit · src/file_{seq}.rs"),
                        at: Timestamp::from_millis(1_795_000_000_000 + seq * 1_000),
                    },
                })
                .collect()
        };

        let mut state = AppState::paired(["work"]);
        state.apply_task(TaskLoad::loaded(
            "work".into(),
            long_task_detail(false),
            Vec::new(),
        ));
        state.toggle_activity("work", TaskId(42));

        let (shown, received) = mpsc::unbounded_channel();
        let feed = crate::Feed { shown, received };
        let screen = crate::Screen::Task {
            space: "work".into(),
            task: TaskId(42),
        };
        let initial_entries = make_entries(41, 60);

        let (window, view) = cx.update(|cx| {
            let (window, view) = gpui_kit::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(Bounds {
                        origin: Point::default(),
                        size: size(px(1180.), px(780.)),
                    })),
                    ..Default::default()
                },
                cx,
                move |window, cx| {
                    cx.new(|cx| {
                        let mut desktop = crate::Desktop::new(
                            state,
                            core,
                            tokio_handle,
                            feed,
                            Some(screen),
                            window,
                            cx,
                        );
                        desktop.task_activity.apply_page(
                            None,
                            initial_entries,
                            Some(ActivityCursor {
                                run: RunId(1),
                                seq: 41,
                            }),
                        );
                        desktop._tasks.clear();
                        desktop
                    })
                },
            )
            .expect("open window");
            (window.downcast::<gpui_kit::base::Root>().unwrap(), view)
        });

        let _ = cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx));
        cx.run_until_parked();
        let _ = cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx));

        // Scroll into Steps (above "Load earlier activity") and load an earlier page.
        for step in 0..8 {
            let _ = cx.update_window(window.into(), |_, window, cx| {
                window.dispatch_event(
                    gpui_kit::PlatformInput::ScrollWheel(ScrollWheelEvent {
                        position: point(px(500.), px(400.)),
                        delta: ScrollDelta::Pixels(point(px(0.), px(-80.))),
                        modifiers: Default::default(),
                        touch_phase: if step == 0 {
                            TouchPhase::Started
                        } else {
                            TouchPhase::Moved
                        },
                    }),
                    cx,
                );
                window.draw(cx).clear(cx);
            });
        }
        let (steps_scroll_before, steps_anchor_before) = cx.update(|cx| {
            let main = view.read(cx).task_main_view.read(cx);
            let top = main.logical_scroll_top();
            (top, main.row_anchor_at(top.item_ix))
        });
        assert!(
            steps_anchor_before
                .as_deref()
                .is_some_and(|a| a.starts_with("ActivityRow")),
            "expected anchor in Steps, got {steps_anchor_before:?}"
        );

        let page2 = make_entries(21, 40);
        cx.update(|cx| {
            view.update(cx, |desktop, cx| {
                desktop.task_activity.apply_page(
                    Some(ActivityCursor {
                        run: RunId(1),
                        seq: 41,
                    }),
                    page2,
                    Some(ActivityCursor {
                        run: RunId(1),
                        seq: 21,
                    }),
                );
                cx.notify();
            });
        });
        let _ = cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx));

        let (steps_scroll_after, steps_anchor_after) = cx.update(|cx| {
            let main = view.read(cx).task_main_view.read(cx);
            let top = main.logical_scroll_top();
            (top, main.row_anchor_at(top.item_ix))
        });
        assert_eq!(steps_anchor_after, steps_anchor_before);
        assert_eq!(steps_scroll_after.item_ix, steps_scroll_before.item_ix);
        assert_eq!(
            steps_scroll_after.offset_in_item,
            steps_scroll_before.offset_in_item
        );

        // Now scroll down into the newest-first Timeline and load another earlier
        // Steps page above it: the visible Timeline row must remain pinned.
        for step in 0..35 {
            let _ = cx.update_window(window.into(), |_, window, cx| {
                window.dispatch_event(
                    gpui_kit::PlatformInput::ScrollWheel(ScrollWheelEvent {
                        position: point(px(500.), px(400.)),
                        delta: ScrollDelta::Pixels(point(px(0.), px(-80.))),
                        modifiers: Default::default(),
                        touch_phase: if step == 0 {
                            TouchPhase::Started
                        } else {
                            TouchPhase::Moved
                        },
                    }),
                    cx,
                );
                window.draw(cx).clear(cx);
            });
        }
        let (tl_scroll_before, tl_anchor_before) = cx.update(|cx| {
            let main = view.read(cx).task_main_view.read(cx);
            let top = main.logical_scroll_top();
            (top, main.row_anchor_at(top.item_ix))
        });
        assert!(
            tl_anchor_before
                .as_deref()
                .is_some_and(|a| a.starts_with("TimelineMoment(")),
            "expected anchor in Timeline, got {tl_anchor_before:?}"
        );

        let page3 = make_entries(1, 20);
        cx.update(|cx| {
            view.update(cx, |desktop, cx| {
                desktop.task_activity.apply_page(
                    Some(ActivityCursor {
                        run: RunId(1),
                        seq: 21,
                    }),
                    page3,
                    None,
                );
                cx.notify();
            });
        });
        let _ = cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx));

        cx.update(|cx| {
            let main = view.read(cx).task_main_view.read(cx);
            let top = main.logical_scroll_top();
            assert_eq!(main.row_anchor_at(top.item_ix), tl_anchor_before);
            assert_eq!(top.offset_in_item, tl_scroll_before.offset_in_item);
            // Steps are newest first and Timeline below stays newest first with Created last.
            assert_eq!(
                main.snapshot.feed_rows.first().map(|f| f.row.text.as_str()),
                Some("src/file_60.rs")
            );
            assert_eq!(
                main.snapshot.feed_rows.last().map(|f| f.row.text.as_str()),
                Some("src/file_1.rs")
            );
            assert!(
                !main
                    .row_keys
                    .iter()
                    .any(|key| matches!(key, TaskRowKey::ActivityEarlier(_)))
            );
            assert_eq!(
                main.snapshot.timeline.last().map(|m| m.id.as_str()),
                Some("created")
            );
        });

        let _ = cx.update_window(window.into(), |_, window, _| window.remove_window());
    }

    #[gpui_kit::test]
    fn focus_composer_on_task_keeps_scroll_position_at_top(cx: &mut TestAppContext) {
        use std::sync::Arc;

        use gpui_kit::{
            AppContext as _, Bounds, Focusable as _, Point, WindowBounds, WindowOptions, px, size,
        };
        use threadlane_client::{ClientCore, ClientDirs};
        use threadlane_desktop::{AppState, TaskLoad};
        use tokio::sync::{RwLock, mpsc};

        cx.update(gpui_kit::init);
        let dir = tempfile::tempdir().expect("tempdir");
        let core = Arc::new(RwLock::new(
            ClientCore::load(ClientDirs::new(dir.path())).expect("empty client core"),
        ));
        let runtime = tokio::runtime::Runtime::new().expect("tokio runtime");
        let tokio_handle = runtime.handle().clone();

        let mut state = AppState::paired(["work"]);
        state.apply_task(TaskLoad::loaded(
            "work".into(),
            long_task_detail(false),
            Vec::new(),
        ));
        let (shown, received) = mpsc::unbounded_channel();
        let feed = crate::Feed { shown, received };
        let screen = crate::Screen::Task {
            space: "work".into(),
            task: TaskId(42),
        };

        let (window, view) = cx.update(|cx| {
            let (window, view) = gpui_kit::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(Bounds {
                        origin: Point::default(),
                        size: size(px(1180.), px(780.)),
                    })),
                    ..Default::default()
                },
                cx,
                move |window, cx| {
                    cx.new(|cx| {
                        let mut desktop = crate::Desktop::new(
                            state,
                            core,
                            tokio_handle,
                            feed,
                            Some(screen),
                            window,
                            cx,
                        );
                        desktop._tasks.clear();
                        desktop
                    })
                },
            )
            .expect("open window");
            (window.downcast::<gpui_kit::base::Root>().unwrap(), view)
        });

        let _ = cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx));
        cx.run_until_parked();
        let _ = cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx));

        let _ = cx.update_window(window.into(), |_, window, cx| {
            view.update(cx, |desktop, cx| desktop.focus_composer(window, cx));
            window.draw(cx).clear(cx);
        });

        let (scroll_y, focused) = cx
            .update_window(window.into(), |_, window, cx| {
                let desktop = view.read(cx);
                (
                    desktop.task_main_view.read(cx).scroll_px_y(),
                    desktop.task_composer.focus_handle(cx).is_focused(window),
                )
            })
            .expect("window update");
        assert!(
            scroll_y.abs() < 1.0,
            "focusing the docked task composer must not jump down to Created, got {scroll_y}"
        );
        assert!(focused, "task composer should receive focus");

        let _ = cx.update_window(window.into(), |_, window, _| window.remove_window());
    }
}
