//! Focused views reached from a project, a routine, or the space sidebar.
use crate::{
    Desktop, Screen, Tab,
    components::{button, field, meta, page_header, section},
    describe,
    icons::AppIcon,
    local_zone,
    tokens::{LG, MD, READING_WIDTH, SCROLLBAR_GUTTER, SM},
};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _,
    button::{Button, ButtonGroup, ButtonVariants as _},
    h_flex,
    input::InputState,
    scroll::ScrollableElement as _,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::collections::HashSet;
use std::sync::Arc;
use threadlane_client::ClientCore;
use threadlane_core::{
    client::{OverviewReply, OverviewRequest},
    ids::{EventId, TaskId, TimerId},
    work::{CacheUsage, Occurrence, OutputSource, RoutineRun, RoutineUsage, RunCursor, UsageGroup},
};
use threadlane_desktop::{Activity, When, count_form, format_count, format_usd};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum WorkPage {
    History {
        timer: TimerId,
        before: Option<EventId>,
    },
    /// One project's run history (#897): its routines' runs, its lead's
    /// failed runs and occurrences that started none. `timer` keeps one
    /// routine's entries.
    Runs {
        project: String,
        timer: Option<TimerId>,
        before: Option<RunCursor>,
    },
    Agenda,
    Tomorrow(String),
    Usage(u32),
    /// Usage by routine over so many days (#909).
    RoutineUsage(u32),
    Outputs {
        project: String,
        search: String,
    },
    Image {
        project: String,
        event: EventId,
        index: u32,
    },
}

impl WorkPage {
    fn query(&self) -> OverviewRequest {
        match self {
            Self::History { timer, before } => OverviewRequest::RoutineHistory {
                timer: *timer,
                before: *before,
            },
            Self::Runs {
                project,
                timer,
                before,
            } => OverviewRequest::ProjectRuns {
                project: Some(project.clone()),
                timer: *timer,
                before: *before,
            },
            Self::Agenda => OverviewRequest::Agenda { tomorrow_in: None },
            Self::Tomorrow(zone) => OverviewRequest::Agenda {
                tomorrow_in: Some(zone.clone()),
            },
            Self::Usage(days) => OverviewRequest::SpaceUsage { days: *days },
            Self::RoutineUsage(days) => OverviewRequest::RoutineUsage { days: *days },
            Self::Outputs { project, search } => OverviewRequest::Outputs {
                project: project.clone(),
                search: search.clone(),
            },
            Self::Image {
                project,
                event,
                index,
            } => OverviewRequest::OutputImage {
                project: project.clone(),
                event: *event,
                index: *index,
            },
        }
    }
    fn title(&self) -> &'static str {
        match self {
            Self::History { .. } | Self::Runs { .. } => "Run history",
            Self::Agenda | Self::Tomorrow(_) => "Routine agenda",
            Self::Usage(_) => "Usage",
            Self::RoutineUsage(_) => "Usage by routine",
            Self::Outputs { .. } => "Project outputs",
            Self::Image { .. } => "Attachment",
        }
    }
}

/// What the project-wide run history says on a hub that predates it (#904).
pub(super) const PROJECT_RUNS_NEED_NEWER_HUB: &str = "This hub is older than the app and has no \
project-wide run history. Update the hub to see all of this project's runs here. Each routine's \
own Run history still opens.";

/// Loads `page` through `ask`. A hub from before project run history (#897,
/// v0.1.71 and older) refuses `project_runs` as an unknown request; one
/// routine's runs then come from its own history, the view such a hub always
/// had, and that page is returned with the answer so the app shows it in
/// place of `page` (#904). The project-wide view has no such stand-in and says
/// to update the hub. Any other error, such as an unreachable hub or a
/// refusal, is shown as it is.
pub(super) async fn load_page<F, Fut>(
    page: &WorkPage,
    ask: F,
) -> Result<(Option<WorkPage>, OverviewReply), String>
where
    F: Fn(OverviewRequest) -> Fut,
    Fut: Future<Output = Result<OverviewReply, threadlane_client::ClientError>>,
{
    match ask(page.query()).await {
        Ok(reply) => Ok((None, reply)),
        Err(error) if threadlane_client::unknown_overview(&error, "project_runs") => match page {
            WorkPage::Runs {
                timer: Some(timer), ..
            } => {
                let history = WorkPage::History {
                    timer: *timer,
                    before: None,
                };
                ask(history.query())
                    .await
                    .map(|reply| (Some(history), reply))
                    .map_err(|e| describe(&e))
            }
            _ => Err(PROJECT_RUNS_NEED_NEWER_HUB.to_owned()),
        },
        Err(error) => Err(describe(&error)),
    }
}

pub(super) struct WorkView {
    data: Option<Result<OverviewReply, String>>,
    loading: bool,
    generation: u64,
    loaded_search: bool,
    expanded_usage: HashSet<(String, String, String)>,
    usage_order: UsageOrder,
    search: Entity<InputState>,
    zone: String,
    manual: std::collections::HashMap<(String, TimerId), (String, bool)>,
}

impl WorkView {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Desktop>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search outputs…"));
        Self {
            data: None,
            loading: false,
            generation: 0,
            manual: Default::default(),
            loaded_search: false,
            expanded_usage: HashSet::new(),
            usage_order: UsageOrder::default(),
            search,
            zone: local_zone().unwrap_or_else(|| "UTC".into()),
        }
    }
    pub(super) fn leave(&mut self) {
        self.generation += 1;
        self.data = None;
        self.loading = false;
        self.loaded_search = false;
        self.expanded_usage.clear();
    }
    fn moment(&self, at: threadlane_core::time::Timestamp, when: &When) -> String {
        jiff::Timestamp::from_millisecond(at.as_millis())
            .ok()
            .and_then(|ts| ts.in_tz(&self.zone).ok())
            .map_or_else(
                || when.moment(at),
                |time| time.strftime("%a %b %d %H:%M %Z").to_string(),
            )
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum UsageOrder {
    #[default]
    Tokens,
    Cost,
    Project,
}

impl UsageOrder {
    const OPTIONS: [(Self, &'static str, &'static str); 3] = [
        (Self::Tokens, "usage-sort-tokens", "Most tokens"),
        (Self::Cost, "usage-sort-cost", "Highest reported cost"),
        (Self::Project, "usage-sort-project", "Project"),
    ];

    fn sorted(self, groups: &[UsageGroup]) -> Vec<&UsageGroup> {
        let mut ordered = groups.iter().collect::<Vec<_>>();
        ordered.sort_by(|a, b| {
            let order = match self {
                Self::Tokens => token_key(b).cmp(&token_key(a)),
                Self::Cost => match (a.cost_reports > 0, b.cost_reports > 0) {
                    (true, true) => b.cost.total_cmp(&a.cost),
                    (a, b) => b.cmp(&a),
                },
                Self::Project => std::cmp::Ordering::Equal,
            };
            order
                .then_with(|| a.project.cmp(&b.project))
                .then_with(|| a.agent.cmp(&b.agent))
                .then_with(|| a.backend.cmp(&b.backend))
        });
        ordered
    }
}

#[derive(Default)]
struct CacheTotals {
    read: u128,
    input: u128,
    reports: u128,
}

impl CacheTotals {
    fn add(mut self, sample: CacheUsage) -> Self {
        self.read += u128::from(sample.read_tokens);
        self.input += u128::from(sample.input_tokens);
        self.reports += u128::from(sample.reports);
        self
    }

    fn percent(&self) -> Option<String> {
        let pct = (self.read.min(self.input).saturating_mul(100)).checked_div(self.input)?;
        Some(format!("{pct}%"))
    }
}

fn token_key(group: &UsageGroup) -> Option<u64> {
    (group.tokens > 0 || group.token_reports > 0).then_some(group.tokens)
}

fn reported_cost(cost: f64, reports: u128) -> String {
    if reports == 0 {
        "—".to_owned()
    } else {
        format_usd(cost)
    }
}

fn usage_metrics(group: Option<&UsageGroup>, compact: bool, cx: &App) -> Div {
    let count = |n| format_count(u128::from(n));
    let cells = [
        ("Runs", 4., group.map(|g| (count(g.runs), None, None))),
        (
            "Run time",
            5.,
            group.map(|g| (format!("{} min", count(g.duration_ms / 60_000)), None, None)),
        ),
        (
            "Reported tokens",
            8.,
            group.map(|g| {
                (
                    token_key(g).map_or_else(|| "—".to_owned(), count),
                    Some(format!(
                        "{} complete {}",
                        count(g.token_reports),
                        count_form(g.token_reports, "report", "reports")
                    )),
                    g.cache
                        .and_then(|cache| CacheTotals::default().add(cache).percent())
                        .map(|percent| format!("{percent} input cached")),
                )
            }),
        ),
        (
            "Reported cost",
            8.,
            group.map(|g| {
                (
                    reported_cost(g.cost, u128::from(g.cost_reports)),
                    Some(format!(
                        "{} cost {}",
                        count(g.cost_reports),
                        count_form(g.cost_reports, "report", "reports")
                    )),
                    None,
                )
            }),
        ),
    ];
    h_flex()
        .items_start()
        .flex_wrap()
        .gap_x_3()
        .gap_y_2()
        .children(cells.map(|(label, width, value)| {
            v_flex()
                .w(rems(width))
                .max_w_full()
                .gap_1()
                .when(!compact, |cell| cell.text_right())
                .children((compact || group.is_none()).then(|| meta(label, cx)))
                .children(value.map(|(value, detail, cache)| {
                    v_flex()
                        .gap_1()
                        .child(div().child(value))
                        .children(detail.map(|detail| meta(detail, cx)))
                        .children(cache.map(|cache| meta(cache, cx)))
                }))
        }))
}

impl Desktop {
    pub(super) fn queuing_routine(&self, space: &str, timer: TimerId) -> bool {
        self.work
            .manual
            .get(&(space.to_owned(), timer))
            .is_some_and(|(_, pending)| *pending)
    }

    pub(super) fn queue_routine(
        &mut self,
        space: String,
        project: String,
        timer: TimerId,
        cx: &mut Context<Self>,
    ) {
        let key = (space.clone(), timer);
        let (request, pending) = self
            .work
            .manual
            .entry(key.clone())
            .or_insert_with(|| (ClientCore::request_id(), false));
        if *pending {
            return;
        }
        *pending = true;
        let request = request.clone();
        let core = Arc::clone(&self.core);
        self.run(
            async move {
                let result = core
                    .read()
                    .await
                    .run_routine_once(Some(&space), timer, request)
                    .await;
                (space, result)
            },
            move |this, (space, result), _| match result {
                Ok(timer) => {
                    this.work.manual.remove(&key);
                    this.state.report(Activity::Done(format!(
                        "Queued routine {} in {project}.",
                        timer.id
                    )));
                    this.state.timer_changed(&space, &project, timer);
                }
                Err(error) => {
                    if let Some((_, pending)) = this.work.manual.get_mut(&key) {
                        *pending = false;
                    }
                    this.state.report(Activity::Failed(describe(&error)));
                }
            },
            cx,
        );
        cx.notify();
    }

    pub(super) fn work_link(
        &self,
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        space: &str,
        page: WorkPage,
        cx: &mut Context<Self>,
    ) -> Button {
        let screen = Screen::Work {
            space: space.to_owned(),
            page,
        };
        button(id.into())
            .small()
            .ghost()
            .label(label.into())
            .on_click(cx.listener(move |this, _, _, cx| this.go(screen.clone(), cx)))
    }
    pub(super) fn load_work(&mut self, space: String, page: WorkPage, cx: &mut Context<Self>) {
        if self.work.loading || self.work.data.is_some() {
            return;
        }
        self.work.loading = true;
        let generation = self.work.generation;
        let core = Arc::clone(&self.core);
        self.run(
            async move {
                let core = core.read().await;
                load_page(&page, |request| async {
                    core.overview(Some(&space), request)
                        .await
                        .map(|(_, reply)| reply)
                })
                .await
            },
            move |this, result, _| {
                if this.work.generation == generation {
                    this.work.loading = false;
                    this.work.data = Some(result.map(|(answered, reply)| {
                        // An older hub answered with one routine's own
                        // history (#904): show that page in place of this one.
                        if let (Some(answered), Screen::Work { page, .. }) =
                            (answered, &mut this.screen)
                        {
                            *page = answered;
                        }
                        reply
                    }));
                }
            },
            cx,
        );
    }
    fn source_task(&self, space: &str, id: TaskId, key: String, cx: &mut Context<Self>) -> Button {
        let screen = Screen::Task {
            space: space.to_owned(),
            task: id,
        };
        button(SharedString::from(key))
            .small()
            .ghost()
            .label(id.to_string())
            .on_click(cx.listener(move |this, _, _, cx| this.go(screen.clone(), cx)))
    }

    fn usage_screen(
        &self,
        space: &str,
        days: u32,
        refresh: Button,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let range = h_flex()
            .gap_1()
            .flex_wrap()
            .children([1, 7, 30, 90].map(|d| {
                let choice = self
                    .work_link(
                        format!("range-{d}"),
                        format!("{d} {}", count_form(d, "day", "days")),
                        space,
                        WorkPage::Usage(d),
                        cx,
                    )
                    .tab_stop(true)
                    .selected(d == days);
                if d == days {
                    choice.secondary().outline()
                } else {
                    choice
                }
            }));
        let range = range.child(div().w(rems(1.))).child(
            self.work_link(
                "usage-by-routine",
                "By routine",
                space,
                WorkPage::RoutineUsage(days),
                cx,
            )
            .tab_stop(true),
        );
        let compact = usage_is_compact(
            window.viewport_size().width,
            window.rem_size(),
            self.sidebar_collapsed,
            self.sidebar_width,
        );
        let border = cx.theme().border;
        let mut body = v_flex().w_full().max_w(READING_WIDTH).mx_auto();
        match &self.work.data {
            Some(Ok(OverviewReply::SpaceUsage { groups })) => {
                let runs = groups.iter().map(|g| u128::from(g.runs)).sum();
                let reports = groups.iter().map(|g| u128::from(g.cost_reports)).sum();
                let cost: f64 = groups.iter().map(|g| g.cost).sum();
                let cache = groups
                    .iter()
                    .filter_map(|group| group.cache)
                    .fold(CacheTotals::default(), CacheTotals::add);
                let runs = format_count(runs);
                let cost = reported_cost(cost, reports);
                body = body.child(
                    h_flex()
                        .items_start()
                        .flex_wrap()
                        .gap_x_8()
                        .gap_y_4()
                        .p_4()
                        .rounded(cx.theme().radius)
                        .bg(cx.theme().muted)
                        .child(
                            v_flex()
                                .min_w(rems(4.))
                                .gap_1()
                                .child(meta("Runs", cx))
                                .child(section(runs.clone()).text_xl()),
                        )
                        .child(
                            v_flex()
                                .flex_1()
                                .flex_basis(rems(14.))
                                .min_w_0()
                                .gap_1()
                                .child(meta("Reported cost", cx))
                                .child(section(cost).text_xl())
                                .child(meta(
                                    format!(
                                        "{} of {runs} runs reported cost",
                                        format_count(reports)
                                    ),
                                    cx,
                                )),
                        )
                        .children(cache.percent().map(|percent| {
                            v_flex()
                                .flex_1()
                                .flex_basis(rems(14.))
                                .min_w_0()
                                .gap_1()
                                .child(meta("Cached input", cx))
                                .child(section(percent).text_xl())
                                .child(meta(
                                    format!(
                                        "{} of {runs} runs reported cache usage",
                                        format_count(cache.reports)
                                    ),
                                    cx,
                                ))
                        })),
                );
                if groups.is_empty() {
                    body =
                        body.child(meta("No runs in this period. Try a longer range.", cx).py_4());
                } else {
                    let order = h_flex()
                        .items_center()
                        .flex_wrap()
                        .gap_1()
                        .child(meta("Sort by", cx))
                        .children(UsageOrder::OPTIONS.map(|(order, id, label)| {
                            let selected = self.work.usage_order == order;
                            let choice = button(id)
                                .small()
                                .tab_stop(true)
                                .label(label)
                                .selected(selected)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.work.usage_order = order;
                                    cx.notify();
                                }));
                            if selected {
                                choice.secondary().outline()
                            } else {
                                choice.ghost()
                            }
                        }));
                    body = body.child(
                        h_flex()
                            .justify_between()
                            .items_center()
                            .flex_wrap()
                            .gap_2()
                            .pt_6()
                            .pb_3()
                            .child(section("Usage breakdown"))
                            .child(order),
                    );
                    if !compact {
                        body = body.child(
                            h_flex()
                                .justify_between()
                                .px_3()
                                .pb_2()
                                .child(meta("Agent", cx))
                                .child(usage_metrics(None, false, cx)),
                        );
                    }
                    body = body.children(
                        self.work
                            .usage_order
                            .sorted(groups)
                            .into_iter()
                            .map(|g| self.usage_group(space, g, compact, border, cx)),
                    );
                }
            }
            None => {
                body = body
                    .child(meta("Loading usage…", cx).py_3())
                    .children((0..3).map(|_| {
                        div()
                            .h_8()
                            .mb_2()
                            .rounded(cx.theme().radius)
                            .bg(cx.theme().skeleton)
                    }));
            }
            Some(Err(error)) => {
                body = body
                    .gap_1()
                    .py_3()
                    .child(section("Couldn’t load usage"))
                    .child(meta(error.clone(), cx))
                    .child(meta("Refresh to try again, or choose another period.", cx));
            }
            _ => body = body.child(meta("The hub returned an unexpected response.", cx)),
        }
        v_flex()
            .flex_1()
            .min_h_0()
            .w_full()
            .gap_4()
            .child(
                div().flex_none().w_full().pr(SCROLLBAR_GUTTER).child(
                    v_flex()
                        .w_full()
                        .max_w(READING_WIDTH)
                        .mx_auto()
                        .gap_2()
                        .child(page_header(
                            "Usage",
                            Some(meta(space.to_owned(), cx)),
                            Some(h_flex().child(refresh.tab_stop(true))),
                        ))
                        .child(range),
                ),
            )
            .child(
                v_flex()
                    .id("work-content")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_y_scrollbar()
                    .child(div().w_full().pr(SCROLLBAR_GUTTER).pb_4().child(body)),
            )
            .into_any_element()
    }

    /// One routine's usage, or a shared bucket's, with links to the run
    /// history of each routine in it (#909).
    fn routine_usage_row(&self, space: &str, usage: &RoutineUsage, cx: &mut Context<Self>) -> Div {
        let lines = RoutineUsageLines::of(usage);
        // A routine can sit in its own row and in a shared one, so each
        // link's ID names its whole bucket, not only its routine.
        let bucket = usage
            .routines
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("_");
        v_flex()
            .gap_1()
            .py_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(section(lines.heading))
            .child(meta(lines.figures, cx))
            .child(
                h_flex()
                    .gap_1()
                    .flex_wrap()
                    .children(usage.routines.iter().map(|timer| {
                        self.work_link(
                            format!("routine-usage-{}-{}-{timer}", usage.project, bucket),
                            if usage.shared() {
                                format!("Runs of #{timer}")
                            } else {
                                "Run history".to_owned()
                            },
                            space,
                            WorkPage::Runs {
                                project: usage.project.clone(),
                                timer: Some(*timer),
                                before: None,
                            },
                            cx,
                        )
                        .tab_stop(true)
                    })),
            )
    }

    fn usage_group(
        &self,
        space: &str,
        group: &UsageGroup,
        compact: bool,
        border: Hsla,
        cx: &mut Context<Self>,
    ) -> Div {
        let key = (
            group.project.clone(),
            group.agent.clone(),
            group.backend.clone(),
        );
        let expanded = self.work.expanded_usage.contains(&key);
        let heading = format!("{} / {} / {}", group.project, group.agent, group.backend);
        let disclosure = (!group.tasks.is_empty()).then(|| {
            let n = group.tasks.len();
            button(format!("usage-tasks-{heading}"))
                .small()
                .ghost()
                .self_start()
                .tab_stop(true)
                .icon(if expanded {
                    AppIcon::ChevronDown
                } else {
                    AppIcon::ChevronRight
                })
                .label(format!(
                    "{} {}",
                    format_count(n as u128),
                    count_form(n, "task", "tasks")
                ))
                .accessibility_label(format!(
                    "{} tasks for {heading}",
                    if expanded { "Hide" } else { "Show" }
                ))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !this.work.expanded_usage.remove(&key) {
                        this.work.expanded_usage.insert(key.clone());
                    }
                    cx.notify();
                }))
        });
        v_flex()
            .gap_2()
            .px_3()
            .py_3()
            .border_t_1()
            .border_color(border)
            .child(
                h_flex()
                    .items_start()
                    .justify_between()
                    .gap_3()
                    .when(compact, |row| row.flex_col().justify_start())
                    .child(
                        v_flex()
                            .min_w_0()
                            .gap_1()
                            .when(compact, |identity| identity.w_full())
                            .when(!compact, |identity| identity.flex_1())
                            .child(
                                div()
                                    .whitespace_normal()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(group.agent.clone()),
                            )
                            .child(
                                h_flex()
                                    .flex_wrap()
                                    .gap_x_2()
                                    .child(meta(group.project.clone(), cx).whitespace_normal())
                                    .child(meta(group.backend.clone(), cx).whitespace_normal()),
                            )
                            .children(disclosure),
                    )
                    .child(
                        usage_metrics(Some(group), compact, cx)
                            .max_w_full()
                            .flex_none(),
                    ),
            )
            .children(expanded.then(|| {
                h_flex()
                    .gap_1()
                    .flex_wrap()
                    .children(group.tasks.iter().map(|id| {
                        self.source_task(space, *id, format!("usage-{heading}-{id}"), cx)
                            .tab_stop(true)
                    }))
            }))
    }

    fn occurrence_row(
        &self,
        space: &str,
        row: &Occurrence,
        when: &When,
        cx: &mut Context<Self>,
    ) -> Div {
        let origin = if row.manual {
            "Run once by owner"
        } else {
            "Scheduled"
        };
        let mut line = v_flex()
            .gap(SM)
            .child(section(format!(
                "{} · {}",
                self.work.moment(row.due, when),
                row.status
            )))
            .child(meta(
                format!("{origin} · {} · Routine #{}", row.project, row.timer),
                cx,
            ));
        if let Some(start) = row.started {
            line = line.child(meta(
                format!("Started {}", self.work.moment(start, when)),
                cx,
            ));
        }
        if row.input_count > 1 {
            line = line.child(meta(
                format!("Shared run · {} input events", row.input_count),
                cx,
            ));
        }
        if let Some(result) = &row.result
            && !result.trim().is_empty()
        {
            line = line.child(self.prose(
                format!("occurrence-{space}-{}", row.event),
                space,
                Some(&row.project),
                result.clone(),
                cx,
            ));
        }
        line.child(
            h_flex().flex_wrap().gap(SM).children(
                row.tasks.iter().map(|id| {
                    self.source_task(space, *id, format!("result-{}-{id}", row.event), cx)
                }),
            ),
        )
    }
    /// One entry of a project's run history: status and start time first,
    /// then how it ended, the error of a failed run and its final note.
    fn run_row(
        &self,
        space: &str,
        project: &str,
        row: &RoutineRun,
        when: &When,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let lines = RunLines::of(row, |at| self.work.moment(at, when));
        let key = run_key(row);
        let mut line = v_flex()
            .id(SharedString::from(format!("run-{key}")))
            .role(Role::Group)
            .aria_label(lines.summary())
            .test_support()
            .gap(SM)
            .py(MD)
            .border_t_1()
            .border_color(cx.theme().border)
            .child(section(lines.heading.clone()))
            .child(meta(lines.origin.clone(), cx));
        if let Some(ended) = &lines.ended {
            line = line.child(meta(ended.clone(), cx));
        }
        if let Some(cause) = &lines.cause {
            line = line.child(meta(cause.clone(), cx));
        }
        if let Some(error) = &lines.error {
            line = line.child(
                div()
                    .whitespace_normal()
                    .text_color(cx.theme().danger)
                    .child(Text::new(
                        SharedString::from(format!("run-error-{key}")).into(),
                        error.clone().into(),
                    )),
            );
        }
        if let Some(note) = row.note.as_ref().filter(|note| !note.trim().is_empty()) {
            line = line.child(self.prose(
                format!("run-note-{key}"),
                space,
                Some(project),
                note.clone(),
                cx,
            ));
        }
        let task = row
            .task
            .map(|id| self.source_task(space, id, format!("run-task-{key}"), cx));
        line.children(task)
    }
    pub(super) fn work_screen(
        &mut self,
        space: &str,
        page: &WorkPage,
        when: &When,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut body = v_flex().gap(MD);
        let header = match page {
            WorkPage::Outputs { project: p, .. } | WorkPage::Image { project: p, .. } => {
                format!("{space} / {p}")
            }
            WorkPage::History { timer, .. }
            | WorkPage::Runs {
                timer: Some(timer), ..
            } => match page {
                WorkPage::Runs { project, .. } => format!("{space} / {project} / Routine #{timer}"),
                _ => format!("{space} / Routine #{timer}"),
            },
            WorkPage::Runs { project, .. } => format!("{space} / {project}"),
            _ => space.to_owned(),
        };
        let refresh = button("refresh-work")
            .small()
            .outline()
            .tab_stop(true)
            .icon(AppIcon::RotateCcw)
            .label("Refresh")
            .disabled(self.work.loading)
            .on_click(cx.listener(|this, _, _, cx| {
                this.work.data = None;
                this.load_screen(cx);
            }));
        if let WorkPage::Usage(days) = page {
            return self.usage_screen(space, *days, refresh, window, cx);
        }
        match (&self.work.data, page) {
            (None, _) => body = body.child(meta("Loading…", cx)),
            (Some(Err(error)), WorkPage::RoutineUsage(_)) if error.contains("routine_usage") => {
                body = body.child(meta(
                    "This hub can’t show usage by routine yet. Update the hub to see it.",
                    cx,
                ));
            }
            (Some(Err(error)), _) => {
                body = body.child(meta(error.clone(), cx).text_color(cx.theme().danger));
            }
            (
                Some(Ok(OverviewReply::RoutineHistory { rows })),
                WorkPage::History { timer, before },
            ) => {
                if rows.is_empty() {
                    body = body.child(meta("No occurrences on this page.", cx));
                }
                for row in rows {
                    body = body.child(self.occurrence_row(space, row, when, cx));
                }
                if before.is_some() {
                    body = body.child(self.work_link(
                        "latest",
                        "Latest occurrences",
                        space,
                        WorkPage::History {
                            timer: *timer,
                            before: None,
                        },
                        cx,
                    ));
                }
                if let Some(last) = rows.last().filter(|_| rows.len() == 50) {
                    body = body.child(self.work_link(
                        "older",
                        "Older occurrences",
                        space,
                        WorkPage::History {
                            timer: *timer,
                            before: Some(last.event),
                        },
                        cx,
                    ));
                }
            }
            (
                Some(Ok(OverviewReply::ProjectRuns { rows })),
                WorkPage::Runs {
                    project,
                    timer,
                    before,
                },
            ) => {
                let page = |before| WorkPage::Runs {
                    project: project.clone(),
                    timer: *timer,
                    before,
                };
                if timer.is_some() {
                    body = body.child(self.work_link(
                        "all-project-runs",
                        "All runs in this project",
                        space,
                        WorkPage::Runs {
                            project: project.clone(),
                            timer: None,
                            before: None,
                        },
                        cx,
                    ));
                }
                if rows.is_empty() {
                    body = body.child(meta("No runs on this page.", cx));
                }
                for row in rows {
                    body = body.child(self.run_row(space, project, row, when, cx));
                }
                if before.is_some() {
                    body =
                        body.child(self.work_link("latest", "Latest runs", space, page(None), cx));
                }
                if let Some(last) = rows.last().filter(|_| rows.len() == 50) {
                    body = body.child(self.work_link(
                        "older",
                        "Older runs",
                        space,
                        page(Some(last.position)),
                        cx,
                    ));
                }
            }
            (Some(Ok(OverviewReply::RoutineUsage { routines })), WorkPage::RoutineUsage(days)) => {
                body = body.child(
                    h_flex()
                        .gap_1()
                        .flex_wrap()
                        .children([1, 7, 30, 90].map(|d| {
                            let choice = self
                                .work_link(
                                    format!("routine-range-{d}"),
                                    format!("{d} {}", count_form(d, "day", "days")),
                                    space,
                                    WorkPage::RoutineUsage(d),
                                    cx,
                                )
                                .tab_stop(true)
                                .selected(d == *days);
                            if d == *days {
                                choice.secondary().outline()
                            } else {
                                choice
                            }
                        }))
                        .child(div().w(rems(1.)))
                        .child(
                            self.work_link(
                                "usage-by-agent",
                                "By agent",
                                space,
                                WorkPage::Usage(*days),
                                cx,
                            )
                            .tab_stop(true),
                        ),
                );
                if routines.is_empty() {
                    body = body.child(meta("No routine runs in this period.", cx).py_4());
                }
                for usage in routines {
                    body = body.child(self.routine_usage_row(space, usage, cx));
                }
            }
            (Some(Ok(OverviewReply::Agenda { recent, upcoming })), _) => {
                let tomorrow = matches!(page, WorkPage::Tomorrow(_));
                body = body.child(
                    ButtonGroup::new("agenda-range")
                        .child(
                            self.work_link("week", "Next 7 days", space, WorkPage::Agenda, cx)
                                .outline()
                                .tab_stop(true)
                                .selected(!tomorrow),
                        )
                        .child(
                            self.work_link(
                                "tomorrow",
                                "Tomorrow",
                                space,
                                WorkPage::Tomorrow(self.work.zone.clone()),
                                cx,
                            )
                            .outline()
                            .tab_stop(true)
                            .selected(tomorrow),
                        ),
                );
                body = body.child(meta(
                    format!("{} · First 100 occurrences", self.work.zone),
                    cx,
                ));
                if upcoming.is_empty() {
                    body = body.child(meta("No routines due.", cx));
                }
                for (index, row) in upcoming.iter().enumerate() {
                    let overlap = index
                        .checked_sub(1)
                        .and_then(|i| upcoming.get(i))
                        .is_some_and(|r| r.due == row.due)
                        || upcoming.get(index + 1).is_some_and(|r| r.due == row.due);
                    body = body.child(
                        h_flex()
                            .gap(SM)
                            .flex_wrap()
                            .child(meta(self.work.moment(row.due, when), cx))
                            .children(overlap.then(|| meta("Same start time", cx)))
                            .child(self.work_link(
                                format!("due-{}-{}", row.timer, row.due.as_millis()),
                                format!(
                                    "{} · {}",
                                    row.project,
                                    row.instruction.lines().next().unwrap_or("Routine")
                                ),
                                space,
                                WorkPage::History {
                                    timer: row.timer,
                                    before: None,
                                },
                                cx,
                            )),
                    );
                }
                body = body.child(section("Recent runs"));
                if recent.is_empty() {
                    body = body.child(meta("No recorded runs.", cx));
                }
                for row in recent {
                    body = body.child(self.work_link(
                        format!("event-{}", row.event),
                        format!(
                            "{} · {} · #{} · {}",
                            self.work.moment(row.due, when),
                            row.project,
                            row.timer,
                            row.status
                        ),
                        space,
                        WorkPage::History {
                            timer: row.timer,
                            before: Some(EventId(row.event.get() + 1)),
                        },
                        cx,
                    ));
                }
            }
            (Some(Ok(OverviewReply::Outputs { rows })), WorkPage::Outputs { project, search }) => {
                if !self.work.loaded_search {
                    self.work
                        .search
                        .update(cx, |input, cx| input.set_value(search.clone(), window, cx));
                    self.work.loaded_search = true;
                }
                let target = project.clone();
                let named = space.to_owned();
                body = body.child(
                    h_flex()
                        .gap(SM)
                        .child(field(&self.work.search).aria_label("Search project outputs"))
                        .child(
                            button("search-outputs")
                                .label("Search")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let search = this.work.search.read(cx).value().to_string();
                                    this.go(
                                        Screen::Work {
                                            space: named.clone(),
                                            page: WorkPage::Outputs {
                                                project: target.clone(),
                                                search,
                                            },
                                        },
                                        cx,
                                    );
                                })),
                        ),
                );
                if rows.is_empty() {
                    body = body.child(meta("No matching outputs.", cx));
                } else {
                    body = body.child(meta("Most recent 100 matches", cx));
                }
                for row in rows {
                    let mut line = h_flex()
                        .gap(SM)
                        .flex_wrap()
                        .child(meta(self.work.moment(row.at, when), cx));
                    let key = match &row.source {
                        OutputSource::Attachment { event, index } => {
                            format!("attachment-{event}-{index}")
                        }
                        OutputSource::Report(path) => format!("report-{path}"),
                        OutputSource::PullRequest(url) => {
                            format!("pr-{url}-{:?}-{}", row.task, row.at.as_millis())
                        }
                    };
                    let task_key = format!("{key}-task");
                    let link = match &row.source {
                        OutputSource::Attachment { event, index } => self.work_link(
                            key,
                            row.name.clone(),
                            space,
                            WorkPage::Image {
                                project: project.clone(),
                                event: *event,
                                index: *index,
                            },
                            cx,
                        ),
                        OutputSource::Report(path) => {
                            let (s, p, path) = (space.to_owned(), project.clone(), path.clone());
                            button(SharedString::from(key))
                                .small()
                                .label(row.name.clone())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.go(
                                        Screen::Project {
                                            space: s.clone(),
                                            project: p.clone(),
                                            tab: Tab::Memory,
                                        },
                                        cx,
                                    );
                                    this.select_memory(&s, &p, &path, cx);
                                }))
                        }
                        OutputSource::PullRequest(url) => {
                            let target = url.clone();
                            button(SharedString::from(key))
                                .small()
                                .label(row.name.clone())
                                .tooltip(target.clone())
                                .disabled(!target.starts_with("https://"))
                                .on_click(move |_, _, cx| {
                                    if target.starts_with("https://") {
                                        cx.open_url(&target);
                                    }
                                })
                        }
                    };
                    line = line.child(link);
                    if let Some(id) = row.task {
                        line = line.child(self.source_task(space, id, task_key, cx));
                    } else if let OutputSource::Attachment { event, .. } = &row.source {
                        line =
                            line.child(meta(format!("Project conversation · message {event}"), cx));
                    } else if let Some(run) = row.run {
                        line = line.child(meta(format!("Run {run}"), cx));
                    }
                    body = body.child(line);
                }
            }
            (Some(Ok(OverviewReply::OutputImage { image })), WorkPage::Image { project, .. }) => {
                body = body
                    .child(self.work_link(
                        "all-outputs",
                        "All outputs",
                        space,
                        WorkPage::Outputs {
                            project: project.clone(),
                            search: String::new(),
                        },
                        cx,
                    ))
                    .children(crate::components::chat_images::previews(
                        std::slice::from_ref(image),
                        cx,
                    ));
            }
            _ => body = body.child(meta("The hub returned an unexpected response.", cx)),
        }
        v_flex()
            .flex_1()
            .min_h_0()
            .w_full()
            .gap(LG)
            .child(
                div()
                    .flex_none()
                    .w_full()
                    .pr(SCROLLBAR_GUTTER)
                    .child(page_header(
                        page.title(),
                        Some(meta(header, cx)),
                        Some(h_flex().child(refresh)),
                    )),
            )
            .child(
                v_flex()
                    .id("work-content")
                    .min_h_0()
                    .flex_1()
                    .w_full()
                    .overflow_y_scrollbar()
                    .child(
                        div()
                            .w_full()
                            .pr(SCROLLBAR_GUTTER)
                            .pb_4()
                            .child(body.w_full().max_w(READING_WIDTH)),
                    ),
            )
            .into_any_element()
    }
}

/// A stable element key for a run history entry.
/// What a row of usage by routine says (#909).
#[derive(Debug, PartialEq, Eq)]
pub(super) struct RoutineUsageLines {
    pub heading: String,
    pub figures: String,
}

impl RoutineUsageLines {
    pub(super) fn of(usage: &RoutineUsage) -> Self {
        let heading = if usage.shared() {
            let routines: Vec<String> = usage.routines.iter().map(|t| format!("#{t}")).collect();
            format!(
                "{} · Shared runs of routines {}",
                usage.project,
                routines.join(", ")
            )
        } else {
            let id = usage
                .routines
                .first()
                .map_or_else(String::new, |t| format!("#{t}"));
            let what = usage
                .instruction
                .as_deref()
                .and_then(|text| text.lines().next())
                .map_or_else(|| "Removed routine".to_owned(), str::to_owned);
            format!("{} · {id} {what}", usage.project)
        };
        let runs = format!(
            "{} {}",
            format_count(u128::from(usage.runs)),
            count_form(usage.runs, "run", "runs")
        );
        let tokens = match usage.median_tokens {
            Some(median) => format!(
                "median {} tokens ({} of {} reported)",
                format_count(u128::from(median)),
                usage.token_reports,
                usage.runs
            ),
            None => "tokens unknown".to_owned(),
        };
        let cost = if usage.cost_reports == 0 {
            "cost unknown".to_owned()
        } else {
            format!(
                "{} reported ({} of {})",
                format_usd(usage.cost),
                usage.cost_reports,
                usage.runs
            )
        };
        Self {
            heading,
            figures: format!("{runs} · {tokens} · {cost}"),
        }
    }
}

fn run_key(row: &RoutineRun) -> String {
    format!("{}-{}", row.position.at.as_millis(), row.position.key)
}

/// What a run history entry says, line by line.
#[derive(Debug, Clone, PartialEq, Eq)]
struct RunLines {
    /// `failed · Started Mon Dec 07 09:00 EST`, or the due time when it never started.
    heading: String,
    /// `Scheduled · Routine #4 · Run 12`, `Run once by owner · …` or `Lead run · Run 12`.
    origin: String,
    /// `Ended Mon Dec 07 09:02 EST · sent`: when it ended and how.
    ended: Option<String>,
    /// `Cause: rate limited by the provider · safe to retry` for a run that
    /// ended without committing (#934).
    cause: Option<String>,
    /// `Error: …` for a run that failed or an occurrence that never ran.
    error: Option<String>,
}

impl RunLines {
    fn of(row: &RoutineRun, moment: impl Fn(threadlane_core::time::Timestamp) -> String) -> Self {
        let heading = match (row.started, row.due) {
            (Some(at), _) => format!("{} · Started {}", row.status, moment(at)),
            (None, Some(at)) => format!("{} · Due {} · not started", row.status, moment(at)),
            (None, None) => format!("{} · not started", row.status),
        };
        let mut origin = vec![match (row.manual, row.timer) {
            (true, _) => "Run once by owner".to_owned(),
            (false, Some(_)) => "Scheduled".to_owned(),
            (false, None) => "Lead run".to_owned(),
        }];
        if row.shared_with.len() > 1 {
            // One run took several routines' events (#905): name each.
            let routines: Vec<String> = row.shared_with.iter().map(|t| format!("#{t}")).collect();
            origin.push(format!("Shared run of routines {}", routines.join(", ")));
        } else if let Some(timer) = row.timer {
            origin.push(format!("Routine #{timer}"));
        }
        if let Some(run) = row.run {
            origin.push(format!("Run {run}"));
        }
        let ended = match (row.ended, &row.outcome) {
            (Some(at), Some(outcome)) => Some(format!("Ended {} · {outcome}", moment(at))),
            (Some(at), None) => Some(format!("Ended {}", moment(at))),
            (None, Some(outcome)) => Some(format!("Ended · {outcome}")),
            (None, None) => None,
        };
        let error = row
            .error
            .as_deref()
            .map(str::trim)
            .filter(|error| !error.is_empty())
            .map(|error| {
                // A wake the triage model kept from the lead is not a failure.
                if error.starts_with(threadlane_core::triage::SILENT_PREFIX) {
                    error.to_owned()
                } else {
                    format!("Error: {error}")
                }
            });
        Self {
            heading,
            origin: origin.join(" · "),
            ended,
            cause: row.failure.map(failure_line),
            error,
        }
    }

    /// Every line in one sentence for assistive technology.
    fn summary(&self) -> String {
        [
            Some(&self.heading),
            Some(&self.origin),
            self.ended.as_ref(),
            self.cause.as_ref(),
            self.error.as_ref(),
        ]
        .into_iter()
        .flatten()
        .cloned()
        .collect::<Vec<_>>()
        .join(". ")
    }
}

/// A run's sanitized failure category and retry-safe flag (#934) in one line.
pub(crate) fn failure_line(class: threadlane_core::model::RunFailureClass) -> String {
    let retry = if class.retry_safe {
        "safe to retry"
    } else {
        "retrying unchanged may not help"
    };
    format!("Cause: {} · {retry}", class.category.label())
}

/// Switches the usage breakdown to compact stacked rows when the content area
/// cannot hold the agent name and numeric columns comfortably at the current
/// zoom and sidebar width.
fn usage_is_compact(
    viewport_width: Pixels,
    rem: Pixels,
    sidebar_collapsed: bool,
    sidebar_width: Pixels,
) -> bool {
    let sidebar = if sidebar_collapsed {
        Pixels::ZERO
    } else {
        sidebar_width
    };
    let content_width =
        (viewport_width - sidebar - LG * 2. - SCROLLBAR_GUTTER).min(READING_WIDTH.to_pixels(rem));
    content_width < rem * 40.
}

#[cfg(test)]
mod usage_tests {
    use gpui_kit::px;

    use super::{CacheTotals, CacheUsage, UsageGroup, UsageOrder, reported_cost, usage_is_compact};

    #[test]
    fn cache_percent_weights_by_input_and_preserves_reported_zero() {
        assert_eq!(CacheTotals::default().percent(), None);
        let cache = CacheTotals::default().add(CacheUsage {
            read_tokens: 0,
            input_tokens: 100,
            reports: 1,
        });
        assert_eq!(cache.percent().as_deref(), Some("0%"));
        let cache = cache.add(CacheUsage {
            read_tokens: 900,
            input_tokens: 900,
            reports: 2,
        });
        assert_eq!(cache.percent().as_deref(), Some("90%"));
        assert_eq!(cache.reports, 3);
    }

    #[test]
    fn usage_sort_puts_measured_zero_before_unknown_and_breaks_ties_by_project() {
        fn group(
            project: &str,
            tokens: u64,
            token_reports: u64,
            cost: f64,
            cost_reports: u64,
        ) -> UsageGroup {
            UsageGroup {
                project: project.into(),
                agent: "Assistant".into(),
                backend: "Codex".into(),
                runs: 1,
                duration_ms: 10,
                tokens,
                token_reports,
                cost,
                cost_reports,
                cache: None,
                tasks: vec![],
            }
        }
        let groups = [
            group("A unknown", 0, 0, 0.0, 0),
            group("B free", 0, 1, 0.0, 1),
            group("D big", 500, 1, 3.0, 1),
            group("C big", 500, 1, 2.0, 1),
        ];
        let projects = |order: UsageOrder| {
            order
                .sorted(&groups)
                .into_iter()
                .map(|group| group.project.as_str())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            projects(UsageOrder::Tokens),
            ["C big", "D big", "B free", "A unknown"]
        );
        assert_eq!(
            projects(UsageOrder::Cost),
            ["D big", "C big", "B free", "A unknown"]
        );
        assert_eq!(
            projects(UsageOrder::Project),
            ["A unknown", "B free", "C big", "D big"]
        );
    }

    #[test]
    fn missing_cost_differs_from_reported_zero() {
        assert_eq!(reported_cost(0.0, 0), "—");
        assert_eq!(reported_cost(0.0, 2), "$0.0000");
        assert_eq!(reported_cost(1.2345, 1), "$1.23");
    }

    #[test]
    fn usage_compact_breakpoint_tracks_sidebar_width_and_zoom() {
        assert!(!usage_is_compact(px(1180.), px(16.), false, px(220.)));
        assert!(usage_is_compact(px(880.), px(16.), false, px(220.)));
        assert!(!usage_is_compact(px(880.), px(16.), true, px(220.)));
        assert!(usage_is_compact(px(1040.), px(16.), false, px(400.)));
        assert!(usage_is_compact(px(1180.), px(24.), false, px(220.)));
    }
}

#[cfg(test)]
mod run_tests {
    use std::sync::Arc;

    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{AppContext as _, SharedString, TestAppContext, WindowOptions, gpui};
    use threadlane_client::{ClientCore, ClientDirs};
    use threadlane_core::client::OverviewReply;
    use threadlane_core::ids::{LaneId, RunId, TaskId, TimerId};
    use threadlane_core::model::{FailureCategory, RunFailureClass};
    use threadlane_core::time::Timestamp;
    use threadlane_core::work::{RoutineRun, RunCursor};
    use threadlane_desktop::AppState;
    use tokio::sync::{RwLock, mpsc};

    use super::{RunLines, WorkPage, run_key};

    fn failed_run() -> RoutineRun {
        RoutineRun {
            position: RunCursor {
                at: Timestamp::from_millis(60_000),
                key: 12,
            },
            run: Some(RunId(12)),
            lane: LaneId(3),
            task: None,
            timer: Some(TimerId(4)),
            shared_with: Vec::new(),
            event: None,
            instruction: Some("Triage issues".into()),
            due: Some(Timestamp::from_millis(0)),
            started: Some(Timestamp::from_millis(60_000)),
            ended: Some(Timestamp::from_millis(120_000)),
            manual: false,
            status: "failed".into(),
            outcome: None,
            error: Some("  codex exited with code 1: rate limited \n".into()),
            failure: Some(RunFailureClass {
                category: FailureCategory::RateLimit,
                retry_safe: true,
            }),
            note: None,
        }
    }

    fn at(stamp: Timestamp) -> String {
        format!("t{}", stamp.as_millis() / 60_000)
    }

    #[test]
    fn a_run_shows_status_start_end_code_and_error() {
        let failed = RunLines::of(&failed_run(), at);
        assert_eq!(failed.heading, "failed · Started t1");
        assert_eq!(failed.origin, "Scheduled · Routine #4 · Run 12");
        assert_eq!(failed.ended.as_deref(), Some("Ended t2"));
        assert_eq!(
            failed.error.as_deref(),
            Some("Error: codex exited with code 1: rate limited")
        );
        assert_eq!(
            failed.cause.as_deref(),
            Some("Cause: rate limited by the provider · safe to retry")
        );
        assert!(failed.summary().contains("Cause: rate limited"));
        let crashed = RunLines::of(
            &RoutineRun {
                failure: Some(RunFailureClass {
                    category: FailureCategory::AgentCrash,
                    retry_safe: false,
                }),
                ..failed_run()
            },
            at,
        );
        assert_eq!(
            crashed.cause.as_deref(),
            Some(
                "Cause: agent crashed or ended without a result · retrying unchanged may not help"
            )
        );

        let sent = RunLines::of(
            &RoutineRun {
                manual: true,
                status: "committed".into(),
                outcome: Some("sent".into()),
                error: None,
                failure: None,
                task: Some(TaskId(7)),
                ..failed_run()
            },
            at,
        );
        assert_eq!(sent.origin, "Run once by owner · Routine #4 · Run 12");
        assert_eq!(sent.ended.as_deref(), Some("Ended t2 · sent"));
        assert_eq!(sent.error, None);
        assert_eq!(sent.cause, None);

        let lead = RunLines::of(
            &RoutineRun {
                timer: None,
                ..failed_run()
            },
            at,
        );
        assert_eq!(lead.origin, "Lead run · Run 12");

        let shared = RunLines::of(
            &RoutineRun {
                shared_with: vec![TimerId(4), TimerId(9)],
                ..failed_run()
            },
            at,
        );
        assert_eq!(
            shared.origin,
            "Scheduled · Shared run of routines #4, #9 · Run 12"
        );
        assert_eq!(
            shared.error.as_deref(),
            Some("Error: codex exited with code 1: rate limited")
        );

        let skipped = RunLines::of(
            &RoutineRun {
                run: None,
                started: None,
                ended: None,
                status: "skipped".into(),
                error: Some("more than 15 min late".into()),
                ..failed_run()
            },
            at,
        );
        assert_eq!(skipped.heading, "skipped · Due t0 · not started");
        assert_eq!(skipped.ended, None);
        assert_eq!(
            skipped.error.as_deref(),
            Some("Error: more than 15 min late")
        );
    }

    #[gpui_kit::test]
    fn the_project_run_history_page_renders_a_failed_run_with_its_error(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let dir = tempfile::tempdir().expect("tempdir");
        let core = Arc::new(RwLock::new(
            ClientCore::load(ClientDirs::new(dir.path())).expect("empty client core"),
        ));
        let runtime = tokio::runtime::Runtime::new().expect("tokio runtime");
        let tokio_handle = runtime.handle().clone();
        let (shown, received) = mpsc::unbounded_channel();
        let state = AppState::paired(["work"]);
        let screen = crate::Screen::Work {
            space: "work".into(),
            page: WorkPage::Runs {
                project: "api".into(),
                timer: Some(TimerId(4)),
                before: None,
            },
        };
        let row = failed_run();
        let key = format!("run-{}", run_key(&row));
        let (window, _view) = cx.update(|cx| {
            gpui_kit::open_window(WindowOptions::default(), cx, move |window, cx| {
                cx.new(|cx| {
                    let feed = crate::Feed { shown, received };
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
                    desktop.work.loading = false;
                    desktop.work.data = Some(Ok(OverviewReply::ProjectRuns { rows: vec![row] }));
                    desktop
                })
            })
            .expect("open window")
        });
        cx.run_until_parked();
        let label = cx
            .update_window(window, |_, window, cx| {
                window.render_frame(cx);
                window
                    .find(SharedString::from(key.clone()))
                    .label()
                    .expect("a label")
                    .to_owned()
            })
            .expect("window");
        assert!(label.starts_with("failed · Started "), "{label}");
        assert!(label.contains("Scheduled · Routine #4 · Run 12"), "{label}");
        assert!(label.contains("Ended "), "{label}");
        assert!(
            label.contains("Error: codex exited with code 1: rate limited"),
            "{label}"
        );
        cx.update_window(window, |_, window, _| {
            assert!(window.try_find("all-project-runs").is_some());
        })
        .expect("window");
        let _ = cx.update_window(window, |_, window, _| window.remove_window());
    }
}

#[cfg(test)]
mod compat_tests {
    use std::sync::Mutex;

    use threadlane_client::ClientError;
    use threadlane_core::client::{ApiError, OverviewReply, OverviewRequest};
    use threadlane_core::ids::{EventId, TimerId};

    use super::{PROJECT_RUNS_NEED_NEWER_HUB, WorkPage, load_page};

    /// A hub as of v0.1.71: it knows routine history, not project runs.
    fn old_hub(
        asked: &Mutex<Vec<OverviewRequest>>,
        request: OverviewRequest,
    ) -> Result<OverviewReply, ClientError> {
        asked.lock().unwrap().push(request.clone());
        match request {
            OverviewRequest::RoutineHistory { .. } => {
                Ok(OverviewReply::RoutineHistory { rows: Vec::new() })
            }
            _ => Err(ClientError::Api {
                space: "work".into(),
                source: ApiError::Invalid(
                    "unknown variant `project_runs`, expected one of `routine_history`".into(),
                ),
            }),
        }
    }

    fn runs(timer: Option<TimerId>) -> WorkPage {
        WorkPage::Runs {
            project: "api".into(),
            timer,
            before: None,
        }
    }

    #[tokio::test]
    async fn a_routine_s_run_history_falls_back_to_its_own_history_on_an_older_hub() {
        let asked = Mutex::new(Vec::new());
        let (page, reply) = load_page(&runs(Some(TimerId(4))), |request| {
            let answer = old_hub(&asked, request);
            async move { answer }
        })
        .await
        .expect("the routine's history");
        assert_eq!(
            page,
            Some(WorkPage::History {
                timer: TimerId(4),
                before: None,
            })
        );
        assert_eq!(reply, OverviewReply::RoutineHistory { rows: Vec::new() });
        assert_eq!(
            asked.lock().unwrap().last(),
            Some(&OverviewRequest::RoutineHistory {
                timer: TimerId(4),
                before: None,
            })
        );
    }

    #[tokio::test]
    async fn older_routine_pages_still_page_on_an_older_hub() {
        let asked = Mutex::new(Vec::new());
        let page = WorkPage::History {
            timer: TimerId(4),
            before: Some(EventId(90)),
        };
        let (answered, _) = load_page(&page, |request| {
            let answer = old_hub(&asked, request);
            async move { answer }
        })
        .await
        .expect("an older page");
        assert_eq!(answered, None, "a history page is already the right one");
        assert_eq!(
            asked.lock().unwrap().as_slice(),
            [OverviewRequest::RoutineHistory {
                timer: TimerId(4),
                before: Some(EventId(90)),
            }]
        );
    }

    #[tokio::test]
    async fn the_project_wide_history_asks_for_a_hub_update_on_an_older_hub() {
        let asked = Mutex::new(Vec::new());
        let error = load_page(&runs(None), |request| {
            let answer = old_hub(&asked, request);
            async move { answer }
        })
        .await
        .expect_err("no stand-in");
        assert_eq!(error, PROJECT_RUNS_NEED_NEWER_HUB);
        assert_eq!(asked.lock().unwrap().len(), 1, "nothing else is asked");
    }

    #[tokio::test]
    async fn other_failures_are_shown_as_they_are() {
        fn failure(which: usize) -> ClientError {
            match which {
                0 => ClientError::Unreachable {
                    space: "work".into(),
                    reason: "connection refused".into(),
                },
                1 => ClientError::Api {
                    space: "work".into(),
                    source: ApiError::Invalid("you are not a member of this space".into()),
                },
                _ => ClientError::Api {
                    space: "work".into(),
                    source: ApiError::Internal("database is locked".into()),
                },
            }
        }
        for which in 0..3 {
            let shown = super::describe(&failure(which));
            let asked = Mutex::new(0);
            let error = load_page(&runs(Some(TimerId(4))), |_| {
                *asked.lock().unwrap() += 1;
                let answer = Err(failure(which));
                async move { answer }
            })
            .await
            .expect_err("a failure");
            assert_eq!(error, shown);
            assert_eq!(*asked.lock().unwrap(), 1, "no fallback for {shown}");
        }
    }

    #[tokio::test]
    async fn a_new_hub_keeps_the_project_view() {
        let (answered, reply) = load_page(&runs(Some(TimerId(4))), |_| async {
            Ok(OverviewReply::ProjectRuns { rows: Vec::new() })
        })
        .await
        .expect("project runs");
        assert_eq!(answered, None);
        assert_eq!(reply, OverviewReply::ProjectRuns { rows: Vec::new() });
    }
}

#[cfg(test)]
mod routine_usage_tests {
    use threadlane_core::ids::{RunId, TimerId};
    use threadlane_core::work::RoutineUsage;

    use super::RoutineUsageLines;

    fn usage(routines: &[i64], runs: u64, token_reports: u64, cost_reports: u64) -> RoutineUsage {
        RoutineUsage {
            project: "web".into(),
            routines: routines.iter().copied().map(TimerId).collect(),
            instruction: (routines.len() == 1).then(|| "Check CI\nthen report".into()),
            runs,
            tokens: 4400,
            token_reports,
            median_tokens: (token_reports > 0).then_some(2200),
            cost: 1.5,
            cost_reports,
            run_ids: vec![RunId(1)],
        }
    }

    #[test]
    fn a_routine_s_line_says_what_was_reported_and_what_is_unknown() {
        assert_eq!(
            RoutineUsageLines::of(&usage(&[7], 3, 2, 1)),
            RoutineUsageLines {
                heading: "web · #7 Check CI".into(),
                figures: "3 runs · median 2,200 tokens (2 of 3 reported) · $1.50 reported (1 of 3)"
                    .into(),
            }
        );
        assert_eq!(
            RoutineUsageLines::of(&usage(&[7], 1, 0, 0)).figures,
            "1 run · tokens unknown · cost unknown"
        );
    }

    #[test]
    fn a_shared_bucket_is_marked_shared_and_names_each_routine() {
        assert_eq!(
            RoutineUsageLines::of(&usage(&[7, 8], 1, 1, 1)).heading,
            "web · Shared runs of routines #7, #8"
        );
    }
}
