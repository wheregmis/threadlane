//! A project (wireframes 2, 3, 4): its tasks by status, the conversation
//! with its lead, the mode of each agent bound in it, and its memory; on
//! its header "Pause project" and "New task", which skips the lead.

use gpui_kit::component::button::{Button, ButtonGroup, ButtonVariants as _};
use gpui_kit::component::input::Textarea;
use gpui_kit::component::menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::scroll::{ScrollableElement as _, ScrollbarAxis};
use gpui_kit::component::separator::Separator;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::tab::{Tab as KitTab, TabBar};
use gpui_kit::component::tag::Tag;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, Selectable as _, Sizable as _, WindowExt as _,
    h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use threadlane_core::ids::TaskId;
use threadlane_core::model::{BackendKind, Mode};
use threadlane_desktop::{
    Consequence, Destination, EarlierStatus, EmptyRegion, LeadPresence, Line, ModeChoice, Part,
    ProjectTasksViewMode, ReplyQuote, SpaceTasksViewMode, TaskGroup, When, build_task_dag,
    message_limit, newest_message, status_label, work_counts, work_elapsed,
};

use super::{delete_project::delete_project_item, empty, gap_line, link, menu_item};
use crate::components::{
    PulseDot, button, card, count, count_badge, decision_scroller, field, meta, page_header,
    section, status_badge, status_dot,
};
use crate::icons::AppIcon;
use crate::tokens::{
    BADGE_RADIUS, BOARD_COLUMN_MIN, CONTROL_HEIGHT, FIELD_RADIUS, LG, MD, MEMORY_LIST_WIDTH,
    READING_WIDTH, ROW_RADIUS, RULES_WIDTH, SCROLLBAR_GUTTER, SHORT_LABEL_WIDTH,
    SIDEBAR_SECTION_MAX_HEIGHT, SIDEBAR_WIDTH, SM, Status, TABULAR, TIMESTAMP_WIDTH, TYPE_BODY,
    TYPE_META, XL, XS,
};
use crate::{Desktop, Screen, Tab};

/// The four positions of the mode control (Plan.md §2.3).
pub(super) const MODES: [(Mode, &str); 4] = [
    (Mode::Off, "Off"),
    (Mode::OnRequest, "On request"),
    (Mode::Assisted, "Assisted"),
    (Mode::Autonomous, "Autonomous"),
];

/// Keep at least 24 rem for the chat when both rails fit.
fn chat_details_in_sheet(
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
    let available = viewport_width - left - LG * 2.;
    available - SIDEBAR_WIDTH - LG < rem * 24.
}

impl Desktop {
    pub(crate) fn space_tasks(
        &self,
        space: &str,
        when: &When,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let known = self.state.space(space);
        let active_projects: Vec<String> = known
            .map(|known| {
                known
                    .active_projects()
                    .filter(|p| !p.is_general)
                    .map(|p| p.name.clone())
                    .collect()
            })
            .unwrap_or_default();

        let view_mode = self.state.space_tasks_view_mode();
        let mode_toggle = ButtonGroup::new("space-tasks-view-mode")
            .child(
                button("space-tasks-mode-list")
                    .small()
                    .outline()
                    .icon(AppIcon::FileText)
                    .label("List")
                    .selected(view_mode == SpaceTasksViewMode::List)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state
                            .set_space_tasks_view_mode(SpaceTasksViewMode::List);
                        cx.notify();
                    })),
            )
            .child(
                button("space-tasks-mode-graph")
                    .small()
                    .outline()
                    .icon(AppIcon::GitFork)
                    .label("Graph")
                    .selected(view_mode == SpaceTasksViewMode::Graph)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state
                            .set_space_tasks_view_mode(SpaceTasksViewMode::Graph);
                        cx.notify();
                    })),
            );

        let new_task_button = (!active_projects.is_empty()).then(|| {
            let in_space = space.to_owned();
            let projects = active_projects.clone();
            let view = cx.entity().downgrade();
            button("space-new-task")
                .small()
                .outline()
                .icon(AppIcon::ListPlus)
                .label("New task…")
                .dropdown_caret(true)
                .dropdown_menu(move |mut menu, _, _| {
                    for project in &projects {
                        let (space, project, view) =
                            (in_space.clone(), project.clone(), view.clone());
                        menu = menu.item(PopupMenuItem::new(project.clone()).on_click(
                            move |_, window, cx| {
                                let _ = view.update(cx, |this, cx| {
                                    this.go(
                                        Screen::Project {
                                            space: space.clone(),
                                            project: project.clone(),
                                            tab: Tab::Tasks,
                                        },
                                        cx,
                                    );
                                    this.show_new_task_form(&space, &project, window, cx);
                                });
                            },
                        ));
                    }
                    menu
                })
        });

        let header_actions = Some(
            h_flex()
                .gap(SM)
                .items_center()
                .child(mode_toggle)
                .children(new_task_button),
        );

        let mut list = v_flex()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .h_full()
            .gap(MD)
            .id("space-tasks")
            .child(page_header(
                "Tasks",
                Some(meta(space.to_owned(), cx)),
                header_actions,
            ));

        if let Some(known) = known {
            if let Some(gap) = known.gap(Part::Tasks) {
                list = list.child(gap_line(&gap, "tasks", space, cx));
            } else if known.tasks.is_empty() {
                list = list.child(meta("No tasks in this space yet.", cx));
                if active_projects.is_empty() && known.gap(Part::Projects).is_none() {
                    let in_space = space.to_owned();
                    list = list.child(
                        h_flex()
                            .gap(SM)
                            .child(
                                button("space-create-project")
                                    .primary()
                                    .label("Create a project")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.go(
                                            Screen::NewProject {
                                                space: in_space.clone(),
                                            },
                                            cx,
                                        )
                                    })),
                            )
                            .children(self.main_chat_screen(space).map(|screen| {
                                button("space-open-chat")
                                    .outline()
                                    .label("Open space chat")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.go(screen.clone(), cx)
                                    }))
                            })),
                    );
                }
            }

            if !known.tasks.is_empty() {
                let filter = self.state.space_task_filter(space);
                let view = self.state.space_tasks_view(space, when);

                // Inline filter bar: status chips + Project & Agent dropdowns.
                let all_space = space.to_owned();
                let mut filters = h_flex().gap(XS).flex_wrap().items_center().child(
                    button("tasks-filter-all")
                        .small()
                        .outline()
                        .label(format!("All  {}", view.total))
                        .selected(filter.status.is_none())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.state.set_space_task_status_filter(&all_space, None);
                            cx.notify();
                        })),
                );
                for &(group, total) in &view.group_counts {
                    let in_space = space.to_owned();
                    filters = filters.child(
                        button(SharedString::from(format!(
                            "tasks-filter-status-{}",
                            group.label()
                        )))
                        .small()
                        .outline()
                        .label(format!("{}  {total}", group.label()))
                        .selected(filter.status == Some(group))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let next =
                                if this.state.space_task_filter(&in_space).status == Some(group) {
                                    None
                                } else {
                                    Some(group)
                                };
                            this.state.set_space_task_status_filter(&in_space, next);
                            cx.notify();
                        })),
                    );
                }

                if view.projects.len() > 1 {
                    let projects = view.projects.clone();
                    let in_space = space.to_owned();
                    let entity = cx.entity().downgrade();
                    let label = filter
                        .project
                        .as_deref()
                        .map_or_else(|| "Project: All".to_owned(), |p| format!("Project: {p}"));
                    filters = filters.child(
                        button("tasks-filter-project")
                            .small()
                            .outline()
                            .selected(filter.project.is_some())
                            .label(label)
                            .dropdown_caret(true)
                            .dropdown_menu(move |mut menu, _, _| {
                                let (space_all, entity_all) = (in_space.clone(), entity.clone());
                                menu = menu.item(PopupMenuItem::new("All projects").on_click(
                                    move |_, _, cx| {
                                        let _ = entity_all.update(cx, |this, cx| {
                                            this.state
                                                .set_space_task_project_filter(&space_all, None);
                                            cx.notify();
                                        });
                                    },
                                ));
                                for project in &projects {
                                    let (space_p, project_p, entity_p) =
                                        (in_space.clone(), project.clone(), entity.clone());
                                    menu = menu.item(PopupMenuItem::new(project.clone()).on_click(
                                        move |_, _, cx| {
                                            let _ = entity_p.update(cx, |this, cx| {
                                                this.state.set_space_task_project_filter(
                                                    &space_p,
                                                    Some(project_p.clone()),
                                                );
                                                cx.notify();
                                            });
                                        },
                                    ));
                                }
                                menu
                            }),
                    );
                }

                if view.agents.len() > 1 {
                    let agents = view.agents.clone();
                    let in_space = space.to_owned();
                    let entity = cx.entity().downgrade();
                    let label = filter
                        .agent
                        .as_deref()
                        .map_or_else(|| "Agent: All".to_owned(), |a| format!("Agent: {a}"));
                    filters = filters.child(
                        button("tasks-filter-agent")
                            .small()
                            .outline()
                            .selected(filter.agent.is_some())
                            .label(label)
                            .dropdown_caret(true)
                            .dropdown_menu(move |mut menu, _, _| {
                                let (space_all, entity_all) = (in_space.clone(), entity.clone());
                                menu = menu.item(PopupMenuItem::new("All agents").on_click(
                                    move |_, _, cx| {
                                        let _ = entity_all.update(cx, |this, cx| {
                                            this.state
                                                .set_space_task_agent_filter(&space_all, None);
                                            cx.notify();
                                        });
                                    },
                                ));
                                for agent in &agents {
                                    let (space_a, agent_a, entity_a) =
                                        (in_space.clone(), agent.clone(), entity.clone());
                                    menu = menu.item(PopupMenuItem::new(agent.clone()).on_click(
                                        move |_, _, cx| {
                                            let _ = entity_a.update(cx, |this, cx| {
                                                this.state.set_space_task_agent_filter(
                                                    &space_a,
                                                    Some(agent_a.clone()),
                                                );
                                                cx.notify();
                                            });
                                        },
                                    ));
                                }
                                menu
                            }),
                    );
                }

                if filter.is_active() {
                    let clear_space = space.to_owned();
                    filters = filters.child(
                        button("tasks-filter-clear")
                            .small()
                            .ghost()
                            .icon(AppIcon::X)
                            .label("Clear filters")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.state.clear_space_task_filter(&clear_space);
                                cx.notify();
                            })),
                    );
                }

                list = list.child(filters);

                if view_mode == SpaceTasksViewMode::Graph {
                    let filtered_tasks: Vec<_> = known
                        .tasks
                        .iter()
                        .filter(|summary| {
                            filter
                                .project
                                .as_deref()
                                .is_none_or(|p| summary.project == p)
                                && filter.agent.as_deref().is_none_or(|a| summary.agent == a)
                                && filter.status.map_or_else(
                                    || !summary.task.is_archived(),
                                    |g| TaskGroup::of_task(&summary.task) == g,
                                )
                        })
                        .cloned()
                        .collect();
                    let dag = build_task_dag(&filtered_tasks, when);
                    list = list.child(self.task_dag_view("space-task-dag", space, dag, cx));
                    return list.into_any_element();
                }

                if view.sections.is_empty() {
                    let clear_space = space.to_owned();
                    list = list.child(
                        h_flex()
                            .gap(SM)
                            .items_center()
                            .child(meta("No tasks match these filters.", cx))
                            .child(
                                button("tasks-empty-clear")
                                    .small()
                                    .ghost()
                                    .label("Clear filters")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.state.clear_space_task_filter(&clear_space);
                                        cx.notify();
                                    })),
                            ),
                    );
                }

                let mono = cx.theme().mono_font_family.clone();
                for group_section in view.sections {
                    let mut block = v_flex().gap(XS);
                    if group_section.group == TaskGroup::Done
                        && filter.status != Some(TaskGroup::Done)
                    {
                        let toggle_space = space.to_owned();
                        block = block.child(
                            button("tasks-toggle-done")
                                .ghost()
                                .small()
                                .self_start()
                                .icon(if group_section.collapsed {
                                    AppIcon::ChevronRight
                                } else {
                                    AppIcon::ChevronDown
                                })
                                .child(
                                    h_flex()
                                        .gap(SM)
                                        .items_center()
                                        .child(group_section.group.label())
                                        .children(count(group_section.total, cx)),
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.state.toggle_done_tasks_expanded(&toggle_space);
                                    cx.notify();
                                })),
                        );
                    } else if group_section.group == TaskGroup::Archived
                        && filter.status != Some(TaskGroup::Archived)
                    {
                        // Archived tasks stay out of the way until asked for.
                        let archived_space = space.to_owned();
                        block = block.child(
                            button("tasks-show-archived")
                                .ghost()
                                .small()
                                .self_start()
                                .icon(AppIcon::ChevronRight)
                                .accessibility_label(format!(
                                    "Show {} archived tasks",
                                    group_section.total
                                ))
                                .child(
                                    h_flex()
                                        .gap(SM)
                                        .items_center()
                                        .child(group_section.group.label())
                                        .children(count(group_section.total, cx)),
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.state.set_space_task_status_filter(
                                        &archived_space,
                                        Some(TaskGroup::Archived),
                                    );
                                    cx.notify();
                                })),
                        );
                    } else {
                        block = block.child(
                            section(group_section.group.label())
                                .children(count(group_section.total, cx)),
                        );
                    }

                    for row in group_section.rows {
                        let screen = Screen::Task {
                            space: space.to_owned(),
                            task: row.id,
                        };
                        let status_kind = Status::task(row.status);
                        let title_color = if row.quiet {
                            cx.theme().muted_foreground
                        } else {
                            cx.theme().foreground
                        };
                        let row_el = button(SharedString::from(format!("space-task-{}", row.id)))
                            .ghost()
                            .w_full()
                            .min_h(CONTROL_HEIGHT)
                            .rounded(ROW_RADIUS)
                            .px(SM)
                            .accessibility_label(format!(
                                "{} {}, {}, {}",
                                row.id, row.title, row.project, row.status
                            ))
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.go(screen.clone(), cx)),
                            )
                            .child(
                                h_flex()
                                    .w_full()
                                    .min_w_0()
                                    .gap(SM)
                                    .items_center()
                                    .child(
                                        h_flex()
                                            .w(TYPE_META)
                                            .flex_none()
                                            .justify_center()
                                            .children(
                                                (!row.quiet).then(|| status_dot(status_kind, cx)),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .w(rems(4.5))
                                            .flex_none()
                                            .text_size(TYPE_META)
                                            .font_family(mono.clone())
                                            .font_features(TABULAR.clone())
                                            .text_color(cx.theme().muted_foreground)
                                            .child(row.id.to_string()),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .text_size(TYPE_BODY)
                                            .text_color(title_color)
                                            .child(row.title),
                                    )
                                    .child(
                                        meta(row.project, cx).w(rems(7.5)).flex_none().truncate(),
                                    )
                                    .child(meta(row.agent, cx).w(rems(6.5)).flex_none().truncate())
                                    .child(
                                        meta(row.time, cx)
                                            .w(rems(5.5))
                                            .flex_none()
                                            .font_features(TABULAR.clone())
                                            .text_right(),
                                    )
                                    .child(
                                        h_flex()
                                            .w(rems(8.5))
                                            .flex_none()
                                            .justify_end()
                                            .children((!row.quiet).then(|| {
                                                status_badge(row.status, status_kind, cx)
                                            })),
                                    ),
                            );
                        block = block.child(row_el);
                    }
                    list = list.child(block);
                }
            }
        }
        list.pr(SCROLLBAR_GUTTER)
            .pb_4()
            .overflow_y_scrollbar()
            .into_any_element()
    }

    pub(crate) fn project(
        &mut self,
        space: &str,
        project: &str,
        tab: Tab,
        when: &When,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if tab == Tab::Conversation && self.is_main_chat(space, project) {
            let context = h_flex().gap(SM).child(meta(space.to_owned(), cx)).children(
                self.state
                    .lead_line(space, project, when)
                    .map(|line| meta(line, cx)),
            );
            // Stop lives on the inline Lead presence row inside the transcript
            // so the Chat header never renders a duplicate Stop control.
            return v_flex()
                .flex_1()
                .min_h_0()
                .min_w_0()
                .w_full()
                .gap(MD)
                .child(
                    div().flex_none().w_full().pr(SCROLLBAR_GUTTER).child(
                        page_header("Chat", Some(context), None)
                            .max_w(READING_WIDTH)
                            .mx_auto(),
                    ),
                )
                .children(self.reference_row(space, project, cx).map(|row| {
                    div()
                        .flex_none()
                        .w_full()
                        .pr(SCROLLBAR_GUTTER)
                        .child(row.w_full().max_w(READING_WIDTH).mx_auto())
                }))
                .child(self.conversation_tab(space, project, when, false, window, cx))
                .into_any_element();
        }
        let (in_space, named) = (space.to_owned(), project.to_owned());
        // Three places: talk to the lead, see the work, set the project up.
        // Keyed by the tab shown, so the bar's sliding indicator starts fresh
        // under it instead of carrying a half-finished slide from another tab.
        let group = ProjectPlace::of(tab);
        let bar = TabBar::new(SharedString::from(format!(
            "project-tabs-{}",
            group.label()
        )))
        .underline()
        .selected_index(group as usize)
        .on_click(cx.listener(move |this, index: &usize, _, cx| {
            let tab = ProjectPlace::ALL
                .get(*index)
                .map_or(Tab::Conversation, |place| place.first_tab());
            this.go(
                Screen::Project {
                    space: in_space.clone(),
                    project: named.clone(),
                    tab,
                },
                cx,
            );
        }))
        .children(ProjectPlace::ALL.map(|place| {
            let label = place.label();
            KitTab::new()
                .label(label)
                .aria_label(label)
                .prefix(Icon::new(place.icon()).small())
                .tooltip(move |window, cx| Tooltip::new(place.tooltip()).build(window, cx))
        }));
        let setup_bar = (group == ProjectPlace::Setup).then(|| {
            let (in_space, named) = (space.to_owned(), project.to_owned());
            TabBar::new(SharedString::from(format!("project-setup-{}", tab.label())))
                .segmented()
                .small()
                .selected_index(
                    SETUP_TABS
                        .iter()
                        .position(|shown| *shown == tab)
                        .unwrap_or(0),
                )
                .on_click(cx.listener(move |this, index: &usize, _, cx| {
                    let tab = SETUP_TABS.get(*index).copied().unwrap_or(Tab::Team);
                    this.go(
                        Screen::Project {
                            space: in_space.clone(),
                            project: named.clone(),
                            tab,
                        },
                        cx,
                    );
                }))
                .children(SETUP_TABS.map(|tab| {
                    let label = setup_label(tab);
                    KitTab::new()
                        .label(label)
                        .aria_label(label)
                        .tooltip(move |window, cx| Tooltip::new(tab.tooltip()).build(window, cx))
                }))
        });
        let archived = self.state.is_archived(space, project);
        let paused = self.state.is_paused(space, project);
        let lead_gap = self.state.project_gap(space, project, Part::Lead);
        let lead = lead_gap
            .is_none()
            .then(|| self.state.lead_line(space, project, when))
            .flatten();
        let lead_error = lead_gap
            .filter(|gap| matches!(gap, threadlane_desktop::Gap::Failed(_)))
            .map(|gap| gap_line(&gap, "lead status", space, cx));
        // On Conversation, the inline Lead presence row owns the Stop button so
        // the header does not duplicate it. Other tabs keep Stop in the header.
        let stop = (tab != Tab::Conversation && !archived)
            .then(|| self.state.lead_stop(space, project))
            .flatten()
            .map(|target| {
                self.stop_button(space, target, format!("Stop the lead of {project}"), cx)
            });
        let ceiling = self.state.project_ceiling(space, project);
        let body = match tab {
            Tab::Tasks => self.tasks_tab(space, project, when, cx),
            Tab::Conversation => self.conversation_tab(
                space,
                project,
                when,
                chat_details_in_sheet(
                    window.viewport_size().width,
                    window.rem_size(),
                    self.sidebar_collapsed,
                    self.sidebar_width,
                ),
                window,
                cx,
            ),
            Tab::Memory => self.memory_tab(space, project, when, cx),
            Tab::Team => self.agents_tab(space, project, cx),
            Tab::Routines => self.routines_tab(space, project, when, cx),
            Tab::Setup => self.setup_tab(space, project, cx),
        };
        let (pause_space, pause_project) = (space.to_owned(), project.to_owned());
        let (task_space, task_project) = (space.to_owned(), project.to_owned());
        let form_open = self.state.task_form(space, project).is_some();
        let mut actions = h_flex().gap(SM).flex_wrap();
        // The same actions on every tab, so they stay where the eye left them.
        {
            actions = actions.child(self.work_link(
                "project-outputs",
                "Outputs",
                space,
                crate::WorkPage::Outputs {
                    project: project.into(),
                    search: String::new(),
                },
                cx,
            ));
        }
        if archived {
            actions = actions.child(
                button("unarchive-project")
                    .small()
                    .outline()
                    .label("Unarchive")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.set_archived(pause_space.clone(), pause_project.clone(), false, cx);
                    })),
            );
            if self.state.offers_delete(space, project) {
                let (space, project) = (space.to_owned(), project.to_owned());
                actions = actions.child(
                    button("delete-archived-project")
                        .small()
                        .danger()
                        .icon(AppIcon::Trash)
                        .label("Delete project…")
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.confirm_project_deletion(
                                space.clone(),
                                project.clone(),
                                window,
                                cx,
                            );
                        })),
                );
            }
        } else {
            let offers_archive = self.state.offers_archive(space, project);
            let offers_delete = self.state.offers_delete(space, project);
            let view = cx.entity().downgrade();
            let (menu_space, menu_project) = (space.to_owned(), project.to_owned());
            actions = actions
                .child(
                    button("new-task")
                        .small()
                        .primary()
                        .icon(AppIcon::ListPlus)
                        .label("New task…")
                        .accessibility_label("Create a task directly")
                        .on_click(cx.listener(move |this, _, window, cx| {
                            if form_open {
                                this.hide_new_task_form(&task_space, &task_project, window, cx);
                            } else {
                                this.show_new_task_form(&task_space, &task_project, window, cx);
                            }
                        })),
                )
                .child(
                    button("project-overflow")
                        .small()
                        .ghost()
                        .label("More")
                        .dropdown_caret(true)
                        .accessibility_label("More project actions")
                        .dropdown_menu(move |mut menu, _, cx| {
                            let (ps, pp) = (pause_space.clone(), pause_project.clone());
                            menu = menu.item(menu_item(
                                &view,
                                if paused {
                                    "Resume project"
                                } else {
                                    "Pause project"
                                },
                                move |this, _, cx| {
                                    this.set_paused(ps.clone(), pp.clone(), !paused, cx);
                                },
                            ));
                            if offers_archive {
                                let action = Consequence::ArchiveProject(
                                    menu_space.clone(),
                                    menu_project.clone(),
                                );
                                menu = menu.item(menu_item(
                                    &view,
                                    "Archive project…",
                                    move |this, window, cx| {
                                        this.confirm_action(action.clone(), window, cx)
                                    },
                                ));
                            }
                            if offers_delete {
                                menu = menu.separator().item(delete_project_item(
                                    &view,
                                    menu_space.clone(),
                                    menu_project.clone(),
                                    cx,
                                ));
                            }
                            menu
                        }),
                );
        }
        let form = (!archived && form_open).then(|| self.task_form(space, project, cx));
        let context = h_flex()
            .gap(SM)
            .flex_wrap()
            .items_center()
            .children(self.work_summary(space, project, cx))
            .child(meta(format!("{space} · Mode {}", mode_name(ceiling)), cx))
            .children(paused.then(|| status_badge("Paused", Status::Waiting, cx)))
            .children(archived.then(|| status_badge("Archived", Status::Idle, cx)))
            .children(lead.map(|line| meta(line, cx)))
            .children(stop);
        v_flex()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .w_full()
            .gap(MD)
            .child(page_header(
                project.to_owned(),
                Some(context),
                Some(actions),
            ))
            // Setup lists them with their addresses.
            .children(
                (tab != Tab::Setup)
                    .then(|| self.reference_row(space, project, cx))
                    .flatten(),
            )
            .child(bar)
            .children(setup_bar)
            .children(lead_error)
            .children(form)
            .child(v_flex().w_full().flex_1().min_h_0().min_w_0().child(body))
            .into_any_element()
    }

    /// The board, then the repositories, agents and machines at a glance.
    fn tasks_tab(
        &self,
        space: &str,
        project: &str,
        when: &When,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let view = cx.entity().downgrade();
        let archived = self.state.is_archived(space, project);
        let mut board_columns = self.state.board(space, project, when);
        // A dragged card can always be dropped on Cancelled, even before any task is there.
        if cx.has_active_drag()
            && !archived
            && !board_columns
                .iter()
                .any(|column| column.title == "Cancelled")
        {
            board_columns.push(threadlane_desktop::Column {
                title: "Cancelled",
                cards: Vec::new(),
                count: 0,
                more: None,
                proposals: Vec::new(),
            });
        }
        let is_empty = self
            .state
            .project_gap(space, project, Part::Tasks)
            .is_none()
            && board_columns.iter().all(|column| column.count == 0);
        let columns = board_columns.into_iter().map(|column| {
            let blank = column.cards.is_empty() && column.proposals.is_empty();
            let status = Status::task(column.title);
            let column_title = column.title;
            let proposals = column.proposals.into_iter().map(|proposal| {
                let id = proposal.id;
                let button = |label, option: Option<String>| {
                    option.map(|option| {
                        let space = space.to_owned();
                        button(SharedString::from(format!("proposal-{space}-{id}-{label}")))
                            .small()
                            .tab_stop(true)
                            .label(label)
                            .accessibility_label(format!("{label} proposal {id}"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.answer(
                                    space.clone(),
                                    id.to_string(),
                                    option.clone(),
                                    None,
                                    cx,
                                );
                            }))
                    })
                };
                card(cx)
                    .p(SM)
                    .border_dashed()
                    .child(div().whitespace_normal().child(proposal.title))
                    .child(meta(proposal.meta, cx))
                    .child(
                        h_flex()
                            .gap(XS)
                            .flex_wrap()
                            .children(button("Start", proposal.start).filter(|_| !archived))
                            .children(
                                button("Decline", proposal.decline)
                                    .filter(|_| !archived)
                                    .map(Button::ghost),
                            ),
                    )
            });
            let cards = column.cards.into_iter().map(|task_card| {
                let screen = Screen::Task {
                    space: space.to_owned(),
                    task: task_card.id,
                };
                let answer = task_card.decision.filter(|_| !archived).map(|decision| {
                    let (space, id, view) = (space.to_owned(), decision.to_string(), view.clone());
                    let options = task_card.options.clone();
                    button(SharedString::from(format!("answer-task-{}", task_card.id)))
                        .small()
                        .primary()
                        .label("Answer")
                        .dropdown_caret(true)
                        .dropdown_menu(move |mut menu, _, _| {
                            for option in &options {
                                let (space, id, option, view) =
                                    (space.clone(), id.clone(), option.clone(), view.clone());
                                menu = menu.item(PopupMenuItem::new(option.clone()).on_click(
                                    move |_, _, cx| {
                                        let _gone = view.update(cx, |this, cx| {
                                            this.answer(
                                                space.clone(),
                                                id.clone(),
                                                option.clone(),
                                                None,
                                                cx,
                                            );
                                        });
                                    },
                                ));
                            }
                            menu
                        })
                });
                let context_screen = screen.clone();
                let id = task_card.id;
                let menu_space = space.to_owned();
                let menu_view = view.clone();
                let group = SharedString::from(format!("board-card-{id}"));
                let quick = (!archived).then(|| self.card_actions(space, &task_card, &group, cx));
                let detail = task_card
                    .meta
                    .strip_prefix(task_card.agent.as_str())
                    .map_or(task_card.meta.as_str(), |rest| {
                        rest.trim_start_matches(" · ")
                    })
                    .to_owned();
                let drag = BoardDrag {
                    space: space.to_owned(),
                    id,
                    title: format!("{id} {}", task_card.title),
                    from: column_title,
                };
                div()
                    .id(SharedString::from(format!("board-menu-{id}")))
                    .group(group)
                    .when(!archived, |this| {
                        this.on_drag(drag, |drag, _, _, cx| cx.new(|_| drag.clone()))
                    })
                    .child(
                        card(cx)
                            .p(SM)
                            .child(
                                button(SharedString::from(format!("card-{}", task_card.id)))
                                    .text()
                                    .w_full()
                                    .accessibility_label(format!(
                                        "Open {} {}",
                                        task_card.id, task_card.title
                                    ))
                                    .child(crate::components::work_label(
                                        task_card.id.to_string(),
                                        task_card.title.clone(),
                                        task_card.elapsed,
                                        status,
                                        cx,
                                    ))
                                    .min_w_0()
                                    .tab_stop(true)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.go(screen.clone(), cx)
                                    })),
                            )
                            .child(
                                h_flex()
                                    .gap(XS)
                                    .min_w_0()
                                    .flex_wrap()
                                    .child(
                                        Tag::secondary()
                                            .small()
                                            .rounded(BADGE_RADIUS)
                                            .text_size(TYPE_META)
                                            .child(task_card.agent.clone()),
                                    )
                                    .children(
                                        (!detail.is_empty()).then(|| meta(detail, cx).min_w_0()),
                                    ),
                            )
                            .children((!task_card.playbooks.is_empty()).then(|| {
                                let shown = task_card.playbooks.iter().take(2);
                                let overflow = task_card.playbooks.len().saturating_sub(2);
                                h_flex()
                                    .gap(XS)
                                    .flex_wrap()
                                    .children(shown.map(|slug| {
                                        Tag::secondary()
                                            .small()
                                            .rounded(BADGE_RADIUS)
                                            .text_size(TYPE_META)
                                            .child(slug.clone())
                                    }))
                                    .children((overflow > 0).then(|| {
                                        Tag::secondary()
                                            .small()
                                            .rounded(BADGE_RADIUS)
                                            .text_size(TYPE_META)
                                            .child(format!("+{overflow}"))
                                    }))
                            }))
                            .children(
                                task_card
                                    .step
                                    .clone()
                                    .map(|step| meta(step, cx).w_full().truncate()),
                            )
                            .children(task_card.merge.clone().map(|merge| meta(merge, cx)))
                            .children(self.pull_strip(space, task_card.id, cx))
                            .children(answer)
                            .children(quick),
                    )
                    .context_menu(move |menu, _, _| {
                        let open = context_screen.clone();
                        let mut menu = menu
                            .item(menu_item(&menu_view, "Open", move |this, _, cx| {
                                this.go(open.clone(), cx)
                            }))
                            .item(menu_item(&menu_view, "Copy id", move |this, _, cx| {
                                this.copy(id.to_string(), cx)
                            }));
                        if task_card.can_cancel && !archived {
                            let space = menu_space.clone();
                            menu = menu.item(menu_item(
                                &menu_view,
                                "Cancel…",
                                move |this, window, cx| {
                                    this.confirm_action(
                                        Consequence::CancelTask(space.clone(), id),
                                        window,
                                        cx,
                                    );
                                },
                            ));
                        }
                        if task_card.can_retry && !archived {
                            let space = menu_space.clone();
                            menu = menu.item(menu_item(&menu_view, "Retry", move |this, _, cx| {
                                this.retry_task(space.clone(), id, cx);
                            }));
                        }
                        if let Some(url) = task_card.review.clone() {
                            menu =
                                menu.item(menu_item(&menu_view, "Open review", move |_, _, cx| {
                                    cx.open_url(&url)
                                }));
                        }
                        for agent in task_card.reassign.iter().filter(|_| !archived) {
                            let (space, agent) = (menu_space.clone(), agent.clone());
                            menu = menu.item(menu_item(
                                &menu_view,
                                format!("Reassign to {agent}"),
                                move |this, _, cx| {
                                    this.reassign_task(space.clone(), id, agent.clone(), cx);
                                },
                            ));
                        }
                        menu
                    })
            });
            let column = v_flex()
                .min_w_0()
                .gap(SM)
                .p(SM)
                .bg(cx.theme().muted)
                .rounded(ROW_RADIUS)
                .drag_over::<BoardDrag>(|style, _, _, cx| {
                    style
                        .bg(cx.theme().accent)
                        .border_1()
                        .border_color(cx.theme().ring)
                })
                .on_drop(cx.listener(move |this, drag: &BoardDrag, window, cx| {
                    this.drop_card(drag, column_title, window, cx);
                }))
                .child(
                    h_flex()
                        .justify_between()
                        .gap(XS)
                        .child(status_badge(column.title, status, cx))
                        .child(count_badge(column.count.to_string(), cx)),
                )
                .children(proposals)
                .children(cards)
                .children(
                    column
                        .more
                        .map(|label| div().text_size(TYPE_META).text_color(muted).child(label)),
                );
            (blank, column)
        });
        // Adjacent empty columns share one grid cell, so the board fits beside the side panel.
        let mut cells = Vec::new();
        let mut blanks = Vec::new();
        for (blank, column) in columns {
            if blank {
                blanks.push(column);
                continue;
            }
            if !blanks.is_empty() {
                cells.push(v_flex().min_w_0().gap(SM).children(blanks.drain(..)));
            }
            cells.push(column);
        }
        if !blanks.is_empty() {
            cells.push(v_flex().min_w_0().gap(SM).children(blanks));
        }
        let column_count = cells.len();
        let board_min = BOARD_COLUMN_MIN * column_count + SM * column_count.saturating_sub(1);
        let view_mode = self.state.project_tasks_view();
        let mode_switcher = h_flex().justify_between().items_center().gap(SM).child(
            ButtonGroup::new("project-tasks-view-mode")
                .child(
                    button("project-tasks-mode-board")
                        .small()
                        .outline()
                        .icon(AppIcon::Columns3)
                        .label("Board")
                        .selected(view_mode == ProjectTasksViewMode::Board)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state
                                .set_project_tasks_view(ProjectTasksViewMode::Board);
                            cx.notify();
                        })),
                )
                .child(
                    button("project-tasks-mode-list")
                        .small()
                        .outline()
                        .icon(AppIcon::FileText)
                        .label("List")
                        .selected(view_mode == ProjectTasksViewMode::List)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state
                                .set_project_tasks_view(ProjectTasksViewMode::List);
                            cx.notify();
                        })),
                )
                .child(
                    button("project-tasks-mode-graph")
                        .small()
                        .outline()
                        .icon(AppIcon::GitFork)
                        .label("Graph")
                        .selected(view_mode == ProjectTasksViewMode::Graph)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state
                                .set_project_tasks_view(ProjectTasksViewMode::Graph);
                            cx.notify();
                        })),
                ),
        );

        // Archived tasks are off the board and lists; the space's Tasks
        // screen and search still find them.
        let project_tasks: Vec<_> = self
            .state
            .project(space, project)
            .map(|view| view.tasks.as_slice())
            .unwrap_or_default()
            .iter()
            .filter(|summary| !summary.task.is_archived())
            .cloned()
            .collect();
        let project_tasks = project_tasks.as_slice();

        let board = match self.state.project_gap(space, project, Part::Tasks) {
            Some(gap) => div()
                .flex_1()
                .min_w_0()
                .child(gap_line(&gap, "tasks", space, cx))
                .into_any_element(),
            None if view_mode == ProjectTasksViewMode::Graph => {
                let dag = build_task_dag(project_tasks, when);
                self.task_dag_view("project-task-dag", space, dag, cx)
            }
            None if view_mode == ProjectTasksViewMode::List => {
                let mut ordered: Vec<_> = project_tasks.iter().collect();
                ordered.sort_by_key(|s| {
                    std::cmp::Reverse((s.completed_at.unwrap_or(s.task.created_at), s.task.id))
                });
                let mono = cx.theme().mono_font_family.clone();
                let mut rows = v_flex()
                    .flex_1()
                    .min_h_0()
                    .gap(XS)
                    .pr(SCROLLBAR_GUTTER)
                    .pb_4()
                    .overflow_y_scrollbar()
                    .id("project-tasks-list");
                for summary in ordered {
                    let task = &summary.task;
                    let screen = Screen::Task {
                        space: space.to_owned(),
                        task: task.id,
                    };
                    let status = status_label(task.status, task.waiting_reason.as_deref());
                    let status_kind = Status::task(status);
                    let quiet = task.status == threadlane_core::model::TaskStatus::Done;
                    let time = work_elapsed(summary, when).unwrap_or_else(|| {
                        when.moment(summary.completed_at.unwrap_or(task.created_at))
                    });
                    rows = rows.child(
                        button(SharedString::from(format!("project-list-task-{}", task.id)))
                            .ghost()
                            .w_full()
                            .min_h(CONTROL_HEIGHT)
                            .rounded(ROW_RADIUS)
                            .px(SM)
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.go(screen.clone(), cx)),
                            )
                            .child(
                                h_flex()
                                    .w_full()
                                    .min_w_0()
                                    .gap(SM)
                                    .items_center()
                                    .child(
                                        h_flex()
                                            .w(TYPE_META)
                                            .flex_none()
                                            .justify_center()
                                            .children(
                                                (!quiet).then(|| status_dot(status_kind, cx)),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .w(rems(4.5))
                                            .flex_none()
                                            .text_size(TYPE_META)
                                            .font_family(mono.clone())
                                            .font_features(TABULAR.clone())
                                            .text_color(muted)
                                            .child(task.id.to_string()),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .text_size(TYPE_BODY)
                                            .text_color(if quiet {
                                                muted
                                            } else {
                                                cx.theme().foreground
                                            })
                                            .child(task.title.clone()),
                                    )
                                    .children((!task.playbooks.is_empty()).then(|| {
                                        let shown = task.playbooks.iter().take(2);
                                        let overflow = task.playbooks.len().saturating_sub(2);
                                        h_flex()
                                            .gap(XS)
                                            .flex_none()
                                            .children(shown.map(|slug| {
                                                Tag::secondary()
                                                    .small()
                                                    .rounded(BADGE_RADIUS)
                                                    .text_size(TYPE_META)
                                                    .child(slug.clone())
                                            }))
                                            .children((overflow > 0).then(|| {
                                                Tag::secondary()
                                                    .small()
                                                    .rounded(BADGE_RADIUS)
                                                    .text_size(TYPE_META)
                                                    .child(format!("+{overflow}"))
                                            }))
                                    }))
                                    .children(
                                        self.pull_strip(space, task.id, cx)
                                            .map(|strip| strip.flex_none().flex_nowrap()),
                                    )
                                    .child(
                                        meta(summary.agent.clone(), cx)
                                            .w(rems(7.))
                                            .flex_none()
                                            .truncate(),
                                    )
                                    .child(
                                        meta(time, cx)
                                            .w(rems(5.5))
                                            .flex_none()
                                            .font_features(TABULAR.clone())
                                            .text_right(),
                                    )
                                    .child(
                                        h_flex().w(rems(8.5)).flex_none().justify_end().children(
                                            (!quiet).then(|| status_badge(status, status_kind, cx)),
                                        ),
                                    ),
                            ),
                    );
                }
                rows.into_any_element()
            }
            None => div()
                .relative()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .child(
                    h_flex()
                        .id("board")
                        .size_full()
                        .items_start()
                        .overflow_scroll()
                        .track_scroll(&self.board_scroll)
                        .child(
                            div()
                                .grid()
                                .grid_cols(column_count as u16)
                                .w_full()
                                .min_w(board_min)
                                .flex_none()
                                .items_start()
                                .gap(SM)
                                .children(cells),
                        ),
                )
                .scrollbar(&self.board_scroll, ScrollbarAxis::Both)
                .into_any_element(),
        };

        let decisions: Vec<_> = self
            .state
            .visible_decisions()
            .filter(|_| !archived)
            .map(|queued| self.decision(queued, when, cx))
            .collect();
        v_flex()
            .flex_1()
            .w_full()
            .h_full()
            .min_h_0()
            .min_w_0()
            .gap(MD)
            .child(mode_switcher)
            .when(!decisions.is_empty(), |column| {
                // Capped and scrollable so decisions never push the board off the page.
                column.child(
                    decision_scroller(
                        "board-decisions",
                        v_flex()
                            .gap(MD)
                            .child(section("Open decisions"))
                            .children(decisions),
                        &self.decision_scroll,
                    )
                    .flex_none()
                    .max_h(relative(0.45)),
                )
            })
            .children(is_empty.then(|| empty(EmptyRegion::Board, cx)))
            .child(board)
            .into_any_element()
    }

    /// Repositories, reference links and machines the project runs with.
    fn setup_tab(&self, space: &str, project: &str, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let archived = self.state.is_archived(space, project);
        let view = self.state.project(space, project);
        let mut side = v_flex().gap(SM);
        let repositories = view
            .map(|view| view.repositories.as_slice())
            .unwrap_or_default();
        side = side.child(section("Repositories").children(count(repositories.len(), cx)));
        let gap = self.state.project_gap(space, project, Part::Repositories);
        if let Some(gap) = &gap {
            side = side.child(gap_line(gap, "repositories", space, cx));
        } else if repositories.is_empty() {
            side = side.child(empty(EmptyRegion::Repositories, cx));
        }
        for repository in repositories {
            side = side.child(
                h_flex()
                    .justify_between()
                    .text_size(TYPE_BODY)
                    .child(repository.name.clone())
                    .child(
                        div()
                            .text_color(muted)
                            .child(repository.default_branch.clone()),
                    ),
            );
        }
        side = side.children((!archived).then(|| self.repository_form(space, project, cx)));
        let mut machines = v_flex().gap(SM).child(section("Machines"));
        if let Some(gap) = self
            .state
            .space(space)
            .and_then(|known| known.gap(Part::Machines))
        {
            machines = machines.child(gap_line(&gap, "machines", space, cx));
        }
        for machine in self
            .state
            .space(space)
            .map(|known| known.machines.as_slice())
            .unwrap_or_default()
        {
            let hub = if machine.is_hub { " · hub" } else { "" };
            let screen = Screen::Machine {
                space: space.to_owned(),
                machine: machine.id,
            };
            machines = machines.child(
                h_flex()
                    .gap(XS)
                    .text_size(TYPE_BODY)
                    .child(
                        link(
                            format!("setup-machine-{}", machine.id),
                            format!("{}{hub}", machine.name),
                        )
                        .flex_1()
                        .min_w_0()
                        .on_click(cx.listener(move |this, _, _, cx| this.go(screen.clone(), cx))),
                    )
                    .child(
                        status_badge(machine.status.to_string(), machine.status.into(), cx)
                            .flex_none(),
                    ),
            );
        }

        let content = v_flex()
            .w_full()
            .max_w(READING_WIDTH)
            .mx_auto()
            .gap(XL)
            .child(side)
            .child(self.reference_settings(space, project, cx))
            .child(machines);
        v_flex()
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scrollbar()
            .id("setup")
            .child(div().w_full().pr(SCROLLBAR_GUTTER).pb_4().child(content))
            .into_any_element()
    }

    pub(crate) fn is_main_chat(&self, space: &str, project: &str) -> bool {
        self.state
            .space(space)
            .and_then(threadlane_desktop::Space::main_chat_project)
            == Some(project)
    }

    pub(crate) fn main_chat_screen(&self, space: &str) -> Option<Screen> {
        let project = self.state.space(space)?.main_chat_project()?;
        Some(Screen::Project {
            space: space.to_owned(),
            project: project.to_owned(),
            tab: Tab::Conversation,
        })
    }

    /// The conversation with the lead, then the tasks and open decisions of
    /// this project.
    fn conversation_tab(
        &self,
        space: &str,
        project: &str,
        when: &When,
        details_in_sheet: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        // Always keep this control and the history status in a single child before the rows.
        let mut history = v_flex().gap(XS).items_start();
        let mut has_header = false;
        if let Some(before) = self.state.earlier(space, project) {
            has_header = true;
            let status = self.state.earlier_status(space, project);
            let label = match status {
                Some(EarlierStatus::Loading) => "Loading earlier messages…",
                Some(EarlierStatus::Failed(error)) => {
                    history = history.child(meta(
                        format!("Could not load earlier messages: {error}"),
                        cx,
                    ));
                    "Retry"
                }
                None => "Show earlier",
            };
            let (space, project) = (space.to_owned(), project.to_owned());
            history = history.child(
                button("earlier")
                    .small()
                    .tab_stop(true)
                    .label(label)
                    .disabled(status == Some(&EarlierStatus::Loading))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.earlier(space.clone(), project.clone(), before, cx);
                    })),
            );
        }
        if let Some(gap) = self.state.project_gap(space, project, Part::Conversation) {
            has_header = true;
            history = history.child(gap_line(&gap, "conversation", space, cx));
        }
        let main_chat = self.is_main_chat(space, project);
        let mut lines = v_flex()
            .w_full()
            .min_w_0()
            .max_w(READING_WIDTH)
            .when(main_chat, |el| el.mx_auto())
            .gap(MD)
            .pb_2()
            .children(has_header.then_some(history));
        let conversation = self.state.conversation(space, project, when);
        let presence = self.state.lead_presence(space, project, when);
        let draft = self.state.lead_draft(space, project, when);
        if conversation.is_empty()
            && presence.is_none()
            && draft.is_none()
            && self
                .state
                .project_gap(space, project, Part::Conversation)
                .is_none()
        {
            if main_chat {
                lines = lines.child(empty(EmptyRegion::Conversation, cx));
            } else {
                lines = lines
                    .child(meta(format!("No messages for {project} yet."), cx))
                    .children(self.main_chat_screen(space).map(|screen| {
                        button("history-main-chat")
                            .self_start()
                            .outline()
                            .label(format!("Open {space} space chat"))
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.go(screen.clone(), cx)),
                            )
                    }));
            }
        }
        let recorded = self.state.recorded(space, project, when);
        let newest = newest_message(&conversation);
        let (run_ink, run_tint) = Status::Running.colors(cx.theme());
        let (fail_ink, fail_tint) = Status::Failed.colors(cx.theme());
        let archived = self.state.is_archived(space, project);
        for (index, line) in conversation.iter().enumerate() {
            let limit = message_limit(newest, index);
            let said = |id: String,
                        who: &str,
                        icon: Option<AppIcon>,
                        time: &str,
                        text: &str,
                        reply: bool| {
                let reply = reply && !archived && !text.trim().is_empty();
                let id = format!("conversation-{space}-{project}-{id}");
                let menu_text = text.to_owned();
                let reply_destination = Destination::Lead(space.to_owned(), project.to_owned());
                let reply_quote = reply.then(|| ReplyQuote::new(who, time, text));
                let button_quote = reply_quote.clone();
                let button_destination = reply_destination.clone();
                let reply_button_id = SharedString::from(format!("reply-{id}"));
                let reply_aria = format!("Reply to {who} at {time}");
                let menu_view = cx.entity().downgrade();
                v_flex()
                    .id(SharedString::from(format!("menu-{id}")))
                    .test_support()
                    .w_full()
                    .gap(XS)
                    .child(
                        h_flex()
                            .w_full()
                            .gap(SM)
                            .items_center()
                            .children(icon.map(|ic| {
                                h_flex()
                                    .size(rems(1.375))
                                    .flex_none()
                                    .items_center()
                                    .justify_center()
                                    .rounded_full()
                                    .bg(run_tint)
                                    .child(Icon::new(ic).xsmall().text_color(run_ink))
                            }))
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .min_w_0()
                                    .child(who.to_owned()),
                            )
                            .child(div().flex_1())
                            .children(button_quote.map(|quote| {
                                let destination = button_destination.clone();
                                button(reply_button_id)
                                    .ghost()
                                    .xsmall()
                                    .flex_none()
                                    .tab_stop(true)
                                    .icon(Icon::new(AppIcon::CornerUpLeft).text_color(muted))
                                    .accessibility_label(reply_aria)
                                    .tooltip("Reply")
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.reply_to(
                                            destination.clone(),
                                            quote.clone(),
                                            window,
                                            cx,
                                        );
                                    }))
                            }))
                            .child(
                                meta(time.to_owned(), cx)
                                    .font_features(TABULAR.clone())
                                    .text_right(),
                            ),
                    )
                    .children((!text.is_empty()).then(|| {
                        self.prose(id, space, Some(project), text.to_owned(), cx)
                            .limit(limit)
                    }))
                    .context_menu(move |menu, _, _| {
                        let text = menu_text.clone();
                        let mut menu =
                            menu.item(menu_item(&menu_view, "Copy text", move |this, _, cx| {
                                this.copy(text.clone(), cx)
                            }));
                        if let Some(quote) = reply_quote.clone() {
                            let destination = reply_destination.clone();
                            menu = menu.item(menu_item(
                                &menu_view,
                                "Reply",
                                move |this, window, cx| {
                                    this.reply_to(destination.clone(), quote.clone(), window, cx)
                                },
                            ));
                        }
                        menu
                    })
            };
            lines = match line {
                Line::Day(day) => lines.child(Separator::horizontal().label(day.clone())),
                Line::Acted { tasks, time } => {
                    lines.child(self.acted_tasks(space, project, tasks, time, cx))
                }
                Line::New => lines.child(Separator::horizontal().label("New")),
                Line::You {
                    id,
                    text,
                    time,
                    images,
                } => lines.child(
                    // Yours sit on the right in the accent tint, so the
                    // lead's replies read as the other side of the talk.
                    h_flex().w_full().justify_end().child(
                        div()
                            .max_w(relative(0.85))
                            .min_w(relative(0.4))
                            .px(MD)
                            .py(SM)
                            .rounded(FIELD_RADIUS)
                            .bg(cx.theme().sidebar_accent)
                            .child(
                                said(
                                    format!("you-{id}"),
                                    "You",
                                    None,
                                    time,
                                    text,
                                    !text.is_empty(),
                                )
                                .children(crate::components::chat_images::previews(images, cx)),
                            ),
                    ),
                ),
                Line::SpaceLead { id, text, time } => {
                    let toggle_key = format!("handoff-space-{space}-{project}-{id}");
                    let expanded = self.state.message_expanded(&toggle_key);
                    let preview = handoff_preview(text);
                    let key_for_click = toggle_key.clone();
                    lines.child(
                        v_flex()
                            .w_full()
                            .gap(XS)
                            .px(MD)
                            .py(SM)
                            .rounded(ROW_RADIUS)
                            .border_1()
                            .border_color(cx.theme().border)
                            .bg(cx.theme().group_box)
                            .child(
                                h_flex()
                                    .w_full()
                                    .gap(SM)
                                    .items_center()
                                    .child(Icon::new(AppIcon::GitFork).xsmall().text_color(muted))
                                    .child(
                                        div()
                                            .text_size(TYPE_META)
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child("Space lead ask"),
                                    )
                                    .child(div().flex_1())
                                    .child(
                                        button(SharedString::from(format!("toggle-{toggle_key}")))
                                            .ghost()
                                            .xsmall()
                                            .icon(if expanded {
                                                AppIcon::ChevronDown
                                            } else {
                                                AppIcon::ChevronRight
                                            })
                                            .label(if expanded { "Hide" } else { "Show" })
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.state.toggle_message(&key_for_click);
                                                cx.notify();
                                            })),
                                    )
                                    .child(
                                        meta(time.clone(), cx)
                                            .font_features(TABULAR.clone())
                                            .text_right(),
                                    ),
                            )
                            .child(if expanded {
                                self.prose(
                                    format!("conversation-{space}-{project}-space-lead-{id}"),
                                    space,
                                    Some(project),
                                    text.clone(),
                                    cx,
                                )
                                .into_any_element()
                            } else {
                                meta(preview, cx).truncate().into_any_element()
                            }),
                    )
                }
                Line::ProjectReply {
                    id,
                    project: from,
                    text,
                    time,
                } => {
                    let screen = Screen::Project {
                        space: space.to_owned(),
                        project: from.clone(),
                        tab: Tab::Conversation,
                    };
                    let toggle_key = format!("handoff-reply-{space}-{project}-{id}");
                    let expanded = self.state.message_expanded(&toggle_key);
                    let preview = handoff_preview(text);
                    let key_for_click = toggle_key.clone();
                    lines.child(
                        v_flex()
                            .w_full()
                            .gap(XS)
                            .px(MD)
                            .py(SM)
                            .rounded(ROW_RADIUS)
                            .border_1()
                            .border_color(cx.theme().border)
                            .bg(cx.theme().group_box)
                            .child(
                                h_flex()
                                    .w_full()
                                    .gap(SM)
                                    .items_center()
                                    .child(Icon::new(AppIcon::GitFork).xsmall().text_color(run_ink))
                                    .child(
                                        div()
                                            .text_size(TYPE_META)
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(format!("{from} lead")),
                                    )
                                    .child(meta("handoff", cx))
                                    .child(
                                        button(SharedString::from(format!("open-reply-{id}")))
                                            .xsmall()
                                            .outline()
                                            .tab_stop(true)
                                            .label(format!("Open {from}"))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.go(screen.clone(), cx)
                                            })),
                                    )
                                    .child(div().flex_1())
                                    .child(
                                        button(SharedString::from(format!("toggle-{toggle_key}")))
                                            .ghost()
                                            .xsmall()
                                            .icon(if expanded {
                                                AppIcon::ChevronDown
                                            } else {
                                                AppIcon::ChevronRight
                                            })
                                            .label(if expanded { "Hide" } else { "Show" })
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.state.toggle_message(&key_for_click);
                                                cx.notify();
                                            })),
                                    )
                                    .child(
                                        meta(time.clone(), cx)
                                            .font_features(TABULAR.clone())
                                            .text_right(),
                                    ),
                            )
                            .child(if expanded {
                                self.prose(
                                    format!("conversation-{space}-{project}-reply-{id}"),
                                    space,
                                    Some(from.as_str()),
                                    text.clone(),
                                    cx,
                                )
                                .into_any_element()
                            } else {
                                meta(preview, cx).truncate().into_any_element()
                            }),
                    )
                }
                Line::Lead {
                    seq,
                    text,
                    time,
                    carded,
                } => {
                    let speaker = if main_chat { "Space Lead" } else { "Lead" };
                    lines.child(
                        v_flex()
                            .w_full()
                            .py(XS)
                            .gap(SM)
                            .child(said(
                                format!("lead-{seq}"),
                                speaker,
                                Some(AppIcon::Bot),
                                time,
                                text,
                                true,
                            ))
                            .children(self.mentioned_tasks(space, project, *seq, text, carded, cx)),
                    )
                }
                Line::Notice { seq, text, time } => lines.child(
                    h_flex()
                        .w_full()
                        .gap(SM)
                        .items_start()
                        .px(SM)
                        .py(XS)
                        .child(status_dot(Status::Idle, cx))
                        .child(
                            div().flex_1().min_w_0().child(
                                self.prose(
                                    format!("conversation-{space}-{project}-notice-{seq}"),
                                    space,
                                    Some(project),
                                    text.clone(),
                                    cx,
                                )
                                .limit(limit),
                            ),
                        )
                        .child(
                            meta(time.clone(), cx)
                                .flex_none()
                                .font_features(TABULAR.clone()),
                        ),
                ),
                Line::Sending {
                    id,
                    text,
                    time,
                    images,
                } => lines.child(
                    // Yours sit on the right in the accent tint, so the
                    // lead's replies read as the other side of the talk.
                    h_flex().w_full().justify_end().child(
                        div()
                            .max_w(relative(0.85))
                            .min_w(relative(0.4))
                            .px(MD)
                            .py(SM)
                            .rounded(FIELD_RADIUS)
                            .bg(cx.theme().sidebar_accent)
                            .child(
                                said(
                                    format!("sending-{id}"),
                                    "You · Sending…",
                                    None,
                                    time,
                                    text,
                                    false,
                                )
                                .children(crate::components::chat_images::previews(images, cx)),
                            ),
                    ),
                ),
                Line::Stopped { time } => lines.child(
                    h_flex()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .px(SM)
                        .py(XS)
                        .child(meta("Lead run stopped", cx))
                        .child(meta(time.clone(), cx).font_features(TABULAR.clone())),
                ),
                Line::DeliveryFailure { id, text, time } => lines.child(
                    v_flex()
                        .w_full()
                        .gap(XS)
                        .px(MD)
                        .py(SM)
                        .rounded(ROW_RADIUS)
                        .border_1()
                        .border_color(fail_ink)
                        .bg(fail_tint)
                        .child(said(
                            format!("failed-{id}"),
                            "Delivery failed",
                            None,
                            time,
                            text,
                            false,
                        )),
                ),
                Line::Digest { digest, time } => lines.child(
                    v_flex()
                        .gap(XS)
                        .child(meta(time.clone(), cx).text_right())
                        .child(self.digest_entry(space, digest.clone(), cx)),
                ),
                Line::Quiet {
                    id,
                    text,
                    toggle,
                    reasons,
                } => {
                    let space = space.to_owned();
                    let id = *id;
                    let in_space = space.clone();
                    let button = button(SharedString::from(format!("quiet-{space}-{id}")))
                        .small()
                        .ghost()
                        .tab_stop(true)
                        .label(*toggle)
                        .accessibility_label(format!("{toggle}: {text}"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.state.toggle_quiet(&in_space, id);
                            cx.notify();
                        }));
                    lines.child(
                        v_flex()
                            .gap(XS)
                            .child(
                                h_flex()
                                    .gap(SM)
                                    .flex_wrap()
                                    .child(
                                        div()
                                            .text_size(TYPE_BODY)
                                            .text_color(muted)
                                            .min_w_0()
                                            .child(text.clone()),
                                    )
                                    .child(button),
                            )
                            .children(reasons.iter().map(|reason| {
                                self.prose(
                                    format!("quiet-{space}-{id}-{}", reason.id),
                                    &space,
                                    Some(project),
                                    format!("{} · {}", reason.time, reason.text),
                                    cx,
                                )
                            })),
                    )
                }
                Line::Decision { card, time, .. } => {
                    match self
                        .state
                        .present_feed_decision(space, project, card, time, when)
                    {
                        Some(display) => lines.child(self.decision_display(display, cx)),
                        None => lines.child(said(
                            format!("decision-{}", card.id),
                            card.label(),
                            None,
                            time,
                            &format!("{}: {}", card.id, card.question),
                            false,
                        )),
                    }
                }
            };
        }
        if let Some(key) = self
            .reveal_linked_decision
            .as_ref()
            .filter(|key| key.space == space)
            && !conversation.iter().any(
                |line| matches!(line, Line::Decision { card, .. } if card.id == key.id.to_string()),
            )
            && let Some(decision) = self.state.linked_decision(space, key.id)
        {
            let queued = threadlane_desktop::Queued {
                space: space.to_owned(),
                decision: decision.clone(),
            };
            lines = lines.child(
                self.decision_display(self.state.present_decision(&queued, project, when), cx),
            );
        }
        if let Some(draft) = draft {
            lines = lines.child(self.lead_draft_message(space, project, main_chat, draft, cx));
        }
        if let Some(presence) = presence {
            lines = lines.child(self.lead_presence_row(space, project, main_chat, presence, cx));
        }
        if let Some(recorded) = recorded {
            lines = lines.child(self.recorded_section(space, project, recorded, cx));
        }

        let held = self
            .state
            .lead_held_for_machine(space, project, &conversation);
        let details = (!main_chat && details_in_sheet).then(|| {
            let (space, project) = (space.to_owned(), project.to_owned());
            button("conversation-details")
                .small()
                .outline()
                .self_start()
                .icon(AppIcon::Columns3)
                .label("Conversation details")
                .on_click(cx.listener(move |_, _, window, cx| {
                    let view = cx.entity().downgrade();
                    let (space, project) = (space.clone(), project.clone());
                    window.open_sheet(cx, move |sheet, window, cx| {
                        let width = RULES_WIDTH
                            .to_pixels(window.rem_size())
                            .min(window.viewport_size().width);
                        let content = view.update(cx, |this, cx| {
                            this.conversation_details(&space, &project, &this.when(), true, cx)
                        });
                        let view = view.clone();
                        sheet
                            .title("Conversation details")
                            .size(width)
                            .resizable(false)
                            .children(content.ok())
                            .on_close(move |_, window, cx| {
                                // Resizing during the sheet can remove its opener.
                                let _gone = view.update(cx, |this, cx| {
                                    if !this.keyboard_focus.contains_focused(window, cx) {
                                        this.keyboard_focus.focus(window, cx);
                                    }
                                });
                            })
                    });
                }))
        });
        let side = (!main_chat && !details_in_sheet).then(|| {
            v_flex()
                .id("conversation-sidebar")
                .w(SIDEBAR_WIDTH)
                .h_full()
                .flex_none()
                .pr(SCROLLBAR_GUTTER)
                .overflow_y_scrollbar()
                .child(self.conversation_details(space, project, when, false, cx))
        });
        h_flex()
            .flex_1()
            .min_h_0()
            .items_start()
            .gap(LG)
            .child(
                v_flex()
                    .flex_1()
                    .h_full()
                    .min_w_0()
                    .gap(SM)
                    .children(details)
                    .child(self.conversation_scroller(
                        space,
                        project,
                        lines,
                        &conversation,
                        has_header,
                        cx,
                    ))
                    .children((!self.state.is_archived(space, project)).then(|| {
                        let page = (space.to_owned(), project.to_owned());
                        let picker = self.to_picker(
                            self.state.chat_target(space, project),
                            move |state, space, project| {
                                state.set_chat_target((&page.0, &page.1), (space, project));
                            },
                            cx,
                        );
                        div()
                            .flex_none()
                            .w_full()
                            .pt_2()
                            .pr(SCROLLBAR_GUTTER)
                            .border_t_1()
                            .border_color(cx.theme().border)
                            .children(held.map(|why| {
                                h_flex()
                                    .gap(XS)
                                    .pb_2()
                                    .max_w(READING_WIDTH)
                                    .when(main_chat, |el| el.mx_auto())
                                    .child(status_dot(Status::Waiting, cx))
                                    .child(meta(why, cx))
                            }))
                            .child(
                                self.render_composer(
                                    threadlane_desktop::Draft::Lead,
                                    "Message the lead",
                                    Some(picker),
                                    window,
                                    cx,
                                )
                                .max_w(READING_WIDTH)
                                .when(main_chat, |el| el.mx_auto()),
                            )
                    })),
            )
            .children(side)
            .into_any_element()
    }

    /// The reply the lead is writing, streamed as it is written (#860). It
    /// reads like the finished message, marked as still being written, and
    /// is replaced by that message when it arrives.
    fn lead_draft_message(
        &self,
        space: &str,
        project: &str,
        main_chat: bool,
        draft: &str,
        cx: &Context<Self>,
    ) -> AnyElement {
        let speaker = if main_chat { "Space Lead" } else { "Lead" };
        let (run_ink, run_tint) = Status::Running.colors(cx.theme());
        v_flex()
            .id("lead-draft")
            .w_full()
            .py(XS)
            .gap(XS)
            .child(
                h_flex()
                    .w_full()
                    .gap(SM)
                    .items_center()
                    .child(
                        h_flex()
                            .size(rems(1.375))
                            .flex_none()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .bg(run_tint)
                            .child(Icon::new(AppIcon::Bot).xsmall().text_color(run_ink)),
                    )
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .min_w_0()
                            .child(speaker),
                    )
                    .child(div().flex_1())
                    .child(meta("Writing…".to_owned(), cx).text_right()),
            )
            .child(self.prose(
                format!("conversation-{space}-{project}-draft"),
                space,
                Some(project),
                draft.to_owned(),
                cx,
            ))
            .into_any_element()
    }

    /// Inline Lead presence row rendered right below the newest chat message on
    /// the Lead spine: waiting after Send, active running step with pulsing dot,
    /// ticking elapsed time and inline Stop, or amber quiet warning after 10 min.
    fn lead_presence_row(
        &self,
        space: &str,
        project: &str,
        main_chat: bool,
        presence: LeadPresence,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let speaker = if main_chat { "Space Lead" } else { "Lead" };
        let archived = self.state.is_archived(space, project);
        let stop = (!archived)
            .then(|| self.state.lead_stop(space, project))
            .flatten()
            .map(|target| {
                let aria = if main_chat {
                    "Stop the space Lead".to_owned()
                } else {
                    format!("Stop the lead of {project}")
                };
                self.inline_stop_button(
                    SharedString::from(format!("lead-presence-stop-{space}-{project}")),
                    space,
                    target,
                    aria,
                    cx,
                )
            });

        let (indicator, bg, border, content, elapsed, action): (
            AnyElement,
            Hsla,
            Hsla,
            AnyElement,
            Option<String>,
            Option<Button>,
        ) = match presence {
            LeadPresence::Waiting => (
                status_dot(Status::Idle, cx).into_any_element(),
                cx.theme().background.opacity(0.),
                cx.theme().border.opacity(0.),
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(TYPE_BODY)
                    .text_color(cx.theme().muted_foreground)
                    .child("Waiting for lead…")
                    .into_any_element(),
                None,
                None,
            ),
            LeadPresence::Running {
                step,
                elapsed,
                stopping,
            } => {
                let status = Status::Running;
                let (ink, tint) = status.colors(cx.theme());
                let dot = PulseDot::new(format!("lead-presence-pulse-{space}-{project}"), status)
                    .into_any_element();
                let step_tip = step.clone();
                let body = h_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(XS)
                    .items_center()
                    .child(
                        div()
                            .flex_none()
                            .text_size(TYPE_BODY)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(status.text(cx.theme()))
                            .child(speaker),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text_size(TYPE_META)
                            .text_color(status.text(cx.theme()).opacity(0.65))
                            .child("·"),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!(
                                "lead-presence-step-{space}-{project}"
                            )))
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(TYPE_BODY)
                            .text_color(cx.theme().foreground)
                            .tooltip(move |window, cx| {
                                Tooltip::new(step_tip.clone()).build(window, cx)
                            })
                            .child(step),
                    )
                    .into_any_element();
                (
                    dot,
                    tint,
                    ink.opacity(0.30),
                    body,
                    Some(elapsed),
                    (!stopping).then_some(stop).flatten(),
                )
            }
            LeadPresence::Quiet { label, elapsed } => {
                let status = Status::Waiting;
                let (ink, tint) = status.colors(cx.theme());
                // Distinct clock shape (and no pulsing motion) alongside amber
                // tint and explicit text so quiet status is never color-only.
                let icon = Icon::new(AppIcon::Clock)
                    .xsmall()
                    .text_color(ink)
                    .into_any_element();
                let body = h_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(XS)
                    .items_center()
                    .child(
                        div()
                            .flex_none()
                            .text_size(TYPE_BODY)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(status.text(cx.theme()))
                            .child(speaker),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text_size(TYPE_META)
                            .text_color(status.text(cx.theme()).opacity(0.65))
                            .child("·"),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(TYPE_BODY)
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(status.text(cx.theme()))
                            .child(label),
                    )
                    .into_any_element();
                (icon, tint, ink.opacity(0.30), body, Some(elapsed), stop)
            }
        };

        h_flex()
            .id(SharedString::from(format!(
                "lead-presence-{space}-{project}"
            )))
            .w_full()
            .min_w_0()
            .gap(SM)
            .px_3()
            .py_2()
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(border)
            .bg(bg)
            .items_center()
            .child(
                // Fixed indicator slot keeps text aligned on one spine across all three states.
                h_flex()
                    .size(rems(1.0))
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .child(indicator),
            )
            .child(content)
            .children(elapsed.map(|elapsed| {
                meta(elapsed, cx)
                    .flex_none()
                    .font_features(TABULAR.clone())
                    .text_right()
            }))
            .children(action.map(|btn| btn.flex_none()))
            .test_support()
    }

    fn open_conversation_detail(
        &mut self,
        screen: Screen,
        in_sheet: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if in_sheet {
            window.close_sheet(cx);
            self.keyboard_focus.focus(window, cx);
        }
        self.go(screen, cx);
    }

    fn conversation_details(
        &self,
        space: &str,
        project: &str,
        when: &When,
        in_sheet: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // Three short sections with room between them; each sizes to what it
        // holds, so none is pushed down or cut off by another.
        let mut side = v_flex().gap(LG).pb(LG);
        let mut tasks_section = v_flex().gap(SM);
        // The hub does not record which message made a task, so the tasks
        // are listed here rather than under the message.
        let tasks: Vec<_> = self
            .state
            .project(space, project)
            .map(|view| view.tasks.as_slice())
            .unwrap_or_default()
            .iter()
            .filter(|summary| !summary.task.is_archived())
            .collect();
        let total_tasks = tasks.len();
        tasks_section = tasks_section.child(
            h_flex()
                .gap(XS)
                .items_center()
                .child(section("Tasks"))
                .children((total_tasks > 0).then(|| count_badge(total_tasks.to_string(), cx))),
        );
        if let Some(gap) = self.state.project_gap(space, project, Part::Tasks) {
            tasks_section = tasks_section.child(gap_line(&gap, "tasks", space, cx));
        } else if tasks.is_empty() {
            tasks_section = tasks_section.child(meta(EmptyRegion::Board.sentence(), cx));
        }
        let mut sorted_tasks: Vec<_> = tasks.iter().collect();
        sorted_tasks.sort_by(|a, b| {
            let active = |status: threadlane_core::model::TaskStatus| match status {
                threadlane_core::model::TaskStatus::WaitingOnYou
                | threadlane_core::model::TaskStatus::Proposed => 0u8,
                threadlane_core::model::TaskStatus::Failed => 1,
                threadlane_core::model::TaskStatus::Running
                | threadlane_core::model::TaskStatus::InReview => 2,
                threadlane_core::model::TaskStatus::Queued
                | threadlane_core::model::TaskStatus::Sleeping => 3,
                threadlane_core::model::TaskStatus::Done
                | threadlane_core::model::TaskStatus::Cancelled => 4,
            };
            active(a.task.status)
                .cmp(&active(b.task.status))
                .then_with(|| {
                    b.completed_at
                        .unwrap_or(b.task.created_at)
                        .cmp(&a.completed_at.unwrap_or(a.task.created_at))
                })
                .then_with(|| b.task.id.cmp(&a.task.id))
        });
        const SIDEBAR_TASKS_SHOWN: usize = 10;
        // Capped with its own scroll so open decisions stay in view below.
        let mut task_list = v_flex().gap(MD).pr(SCROLLBAR_GUTTER);
        for summary in sorted_tasks.into_iter().take(SIDEBAR_TASKS_SHOWN) {
            let screen = Screen::Task {
                space: space.to_owned(),
                task: summary.task.id,
            };
            let status = status_label(summary.task.status, summary.task.waiting_reason.as_deref());
            task_list = task_list.child(
                v_flex()
                    .gap(XS)
                    .min_w_0()
                    .child(
                        link(
                            format!("from-{}", summary.task.id),
                            format!("{} {}", summary.task.id, summary.task.title),
                        )
                        .on_click(cx.listener(
                            move |this, _, window, cx| {
                                this.open_conversation_detail(screen.clone(), in_sheet, window, cx);
                            },
                        )),
                    )
                    .child(
                        h_flex()
                            .gap(XS)
                            .justify_between()
                            .w_full()
                            .child(status_badge(status, Status::task(status), cx))
                            .children(threadlane_desktop::work_started(summary).map(|since| {
                                crate::components::Elapsed::new(
                                    format!("elapsed-{space}-{}", summary.task.id),
                                    since,
                                )
                            })),
                    ),
            );
        }
        if total_tasks > 0 {
            tasks_section = tasks_section.child(
                task_list
                    .id("conversation-sidebar-tasks")
                    .flex_none()
                    .max_h(SIDEBAR_SECTION_MAX_HEIGHT)
                    .overflow_y_scrollbar(),
            );
        }
        if total_tasks > SIDEBAR_TASKS_SHOWN {
            let all_screen = Screen::Project {
                space: space.to_owned(),
                project: project.to_owned(),
                tab: Tab::Tasks,
            };
            tasks_section = tasks_section.child(
                button("sidebar-all-tasks")
                    .small()
                    .ghost()
                    .self_start()
                    .label(format!("View all {total_tasks} tasks"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_conversation_detail(all_screen.clone(), in_sheet, window, cx);
                    })),
            );
        }
        side = side.child(tasks_section);

        let open: Vec<_> = self
            .state
            .queue()
            .iter()
            .filter(|queued| {
                queued.space == space
                    && self.state.project_name(space, queued.decision.project_id) == Some(project)
            })
            .collect();
        let mut decisions = v_flex().gap(SM).child(
            h_flex()
                .gap(XS)
                .items_center()
                .child(section("Open decisions"))
                .children((!open.is_empty()).then(|| count_badge(open.len().to_string(), cx))),
        );
        let decision_gap = self
            .state
            .space(space)
            .and_then(|space| space.gap(Part::Decisions));
        if let Some(gap) = decision_gap {
            decisions = decisions.child(gap_line(&gap, "decisions", space, cx));
        } else if open.is_empty() {
            decisions = decisions.child(meta(EmptyRegion::Decisions.sentence(), cx));
        }
        for queued in open {
            let key = threadlane_desktop::DecisionKey::from(queued);
            decisions = decisions.child(
                v_flex()
                    .gap(XS)
                    .min_w_0()
                    .child(
                        link(
                            format!("side-decision-{}", queued.decision.id),
                            format!("{} {}", queued.decision.id, queued.decision.question),
                        )
                        .on_click(cx.listener(
                            move |this, _, window, cx| {
                                // Ring the card in the conversation and bring it into
                                // view, adding it when it is outside the loaded page.
                                if in_sheet {
                                    window.close_sheet(cx);
                                    this.keyboard_focus.focus(window, cx);
                                }
                                this.reveal_linked_decision = Some(key.clone());
                                this.state.select_decision(key.clone());
                                this.scroll_to_decision
                                    .set(crate::keyboard::DecisionScroll::Card);
                                cx.notify();
                            },
                        )),
                    )
                    .child(meta(
                        format!("Asked {}", when.moment(queued.decision.created_at)),
                        cx,
                    )),
            );
        }
        side = side.child(decisions);

        let mut knows_section = v_flex().gap(SM).child(section("What the lead knows"));
        match self.state.lead_knows(space, project) {
            Some(knows) => {
                for line in knows.lines() {
                    knows_section = knows_section.child(div().text_size(TYPE_BODY).child(line));
                }
            }
            None => {
                let gap = self
                    .state
                    .memory_gap(space, project)
                    .unwrap_or(threadlane_desktop::Gap::Loading);
                knows_section = knows_section.child(gap_line(&gap, "memory", space, cx));
            }
        }
        let memory = Screen::Project {
            space: space.to_owned(),
            project: project.to_owned(),
            tab: Tab::Memory,
        };
        side.child(
            knows_section.child(
                button("open-memory")
                    .small()
                    .self_start()
                    .icon(AppIcon::BookOpen)
                    .label("Open memory")
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_conversation_detail(memory.clone(), in_sheet, window, cx);
                    })),
            ),
        )
        .into_any_element()
    }

    /// The files this project's runs can see, by group, and the one selected
    /// with its versions and your Edit / Save / Delete (wireframe "Memory").
    fn memory_tab(
        &self,
        space: &str,
        project: &str,
        when: &When,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let mut list = v_flex()
            .w(MEMORY_LIST_WIDTH)
            .flex_none()
            .h_full()
            .pr(SCROLLBAR_GUTTER)
            .pb_4()
            .overflow_y_scrollbar()
            .id("memory-list")
            .gap(SM);
        if let Some(gap) = self.state.memory_gap(space, project) {
            list = list.child(gap_line(&gap, "memory", space, cx));
        }
        let groups = self.state.memory_groups(space, project);
        if groups.is_empty() && self.state.memory_gap(space, project).is_none() {
            list = list.child(empty(EmptyRegion::Memory, cx));
        }
        for group in groups {
            list = list.child(section(group.title));
            for row in group.files {
                let shown = row.path.clone();
                let (in_space, named, path) = (space.to_owned(), project.to_owned(), row.path);
                list = list.child(
                    v_flex()
                        .child(
                            crate::components::row(
                                format!("memory-{path}"),
                                AppIcon::FileText,
                                row.title,
                                None,
                                false,
                                row.selected,
                                cx,
                            )
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.select_memory(&in_space, &named, &path, cx);
                                },
                            )),
                        )
                        .child(meta(shown, cx).px(MD)),
                );
            }
        }

        let mut detail = v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .pr(SCROLLBAR_GUTTER)
            .pb_4()
            .overflow_y_scrollbar()
            .id("memory-file")
            .gap(SM);
        detail = detail.child(self.dreaming_settings(space, project, when, cx));
        match self.state.memory_selected(space, project) {
            None => {
                detail = detail.child(
                    div()
                        .text_size(TYPE_BODY)
                        .text_color(muted)
                        .child("Choose a file to see what it says and who wrote it."),
                );
            }
            Some(path) => {
                let file = self.state.memory_file(space, project);
                let archived = self.state.is_archived(space, project);
                let can_edit = self.state.memory_can_edit(space, project);
                let editing = !archived && self.state.memory_editing(space, project);
                detail = detail.child(section(path.to_owned()));
                let mut actions = h_flex().gap(SM);
                if can_edit && !archived {
                    let (in_space, named) = (space.to_owned(), project.to_owned());
                    if editing {
                        let (save_space, save_project) = (in_space.clone(), named.clone());
                        actions = actions
                            .child(
                                button("memory-save")
                                    .primary()
                                    .icon(AppIcon::Save)
                                    .label("Save")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.change_memory(
                                            save_space.clone(),
                                            save_project.clone(),
                                            true,
                                            cx,
                                        );
                                    })),
                            )
                            .child(
                                button("memory-cancel")
                                    .icon(AppIcon::X)
                                    .label("Cancel")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.edit_memory(&in_space, &named, false, cx);
                                    })),
                            );
                    } else {
                        let delete = Consequence::DeleteMemory(
                            in_space.clone(),
                            named.clone(),
                            path.to_owned(),
                        );
                        actions = actions
                            .child(
                                button("memory-edit")
                                    .icon(AppIcon::Pencil)
                                    .label("Edit")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.edit_memory(&in_space, &named, true, cx);
                                    })),
                            )
                            .child(
                                button("memory-delete")
                                    .ghost()
                                    .icon(AppIcon::Trash)
                                    .label("Delete…")
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.confirm_action(delete.clone(), window, cx);
                                    })),
                            );
                    }
                } else if file.is_some() && !can_edit {
                    actions = actions.child(
                        div()
                            .text_size(TYPE_BODY)
                            .text_color(muted)
                            .child("Written by the hub from the files next to it."),
                    );
                }
                detail = detail.child(actions);
                if let Some(why) = self.state.memory_refused(space, project) {
                    detail = detail.child(crate::components::empty_state(
                        format!("Could not change {path}."),
                        Some(why),
                        cx,
                    ));
                }
                detail = match (file, editing) {
                    (_, true) => {
                        detail.child(Textarea::new(&self.memory_editor).rounded(FIELD_RADIUS))
                    }
                    (Some(file), false) => detail.child(
                        div()
                            .p(SM)
                            .text_size(TYPE_BODY)
                            .bg(cx.theme().muted)
                            .rounded(ROW_RADIUS)
                            .whitespace_normal()
                            .child(self.prose(
                                format!("memory-body-{space}-{project}-{path}"),
                                space,
                                Some(project),
                                file.content.clone(),
                                cx,
                            )),
                    ),
                    (None, false) => {
                        detail.child(div().text_size(TYPE_BODY).text_color(muted).child(
                            if can_edit {
                                "Not written yet. Instructions are loaded into every run."
                            } else {
                                "This file is deleted."
                            },
                        ))
                    }
                };
                detail = detail.child(section("Versions"));
                let versions = self.state.memory_version_rows(space, project, when);
                if let Some(gap) = self.state.memory_versions_gap(space, project) {
                    detail = detail.child(gap_line(&gap, "memory versions", space, cx));
                } else if versions.is_empty() {
                    detail = detail.child(empty(EmptyRegion::MemoryVersions, cx));
                }
                detail = detail.children(versions.into_iter().map(|row| {
                    let (in_space, named) = (space.to_owned(), project.to_owned());
                    let label = if row.current {
                        format!("{} · current", row.label)
                    } else {
                        row.label
                    };
                    button(format!(
                        "memory-version-{space}-{project}-{path}-{}",
                        row.version
                    ))
                    .ghost()
                    .label(label.clone())
                    .accessibility_label(format!("Inspect {label}"))
                    .tab_stop(true)
                    .selected(row.selected)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.state
                            .inspect_memory_version(&in_space, &named, row.version);
                        cx.notify();
                    }))
                }));
                if let Some(version) = self.state.memory_inspected(space, project) {
                    detail =
                        detail.child(section(format!("Version {} · read-only", version.version)));
                    if version.deleted {
                        detail = detail.child(meta(
                            "This version records a deletion; it has no file contents.",
                            cx,
                        ));
                    } else {
                        detail = detail.child(self.prose(
                            format!(
                                "memory-history-{space}-{project}-{path}-{}",
                                version.version
                            ),
                            space,
                            Some(project),
                            version.content.clone(),
                            cx,
                        ));
                    }
                }
            }
        }
        h_flex()
            .flex_1()
            .min_h_0()
            .items_start()
            .gap(LG)
            .child(list)
            .child(detail)
            .into_any_element()
    }

    fn dreaming_settings(
        &self,
        space: &str,
        project: &str,
        when: &When,
        cx: &mut Context<Self>,
    ) -> Div {
        let card = self.state.dreaming_card(space, project, when);
        let disabled = card.disabled || self.state.is_archived(space, project);
        let muted = cx.theme().muted_foreground;
        let (in_space, named) = (space.to_owned(), project.to_owned());
        let mut panel = v_flex()
            .gap(SM)
            .p(MD)
            .rounded(ROW_RADIUS)
            .border_1()
            .border_color(cx.theme().border)
            .child(
                Switch::new("dreaming-switch")
                    .label("Dreaming")
                    .accessibility_label("Dreaming")
                    .checked(card.enabled)
                    .disabled(disabled)
                    .on_click(cx.listener(move |this, checked: &bool, _, cx| {
                        this.toggle_dreaming(in_space.clone(), named.clone(), *checked, cx);
                    })),
            )
            .child(meta("Reviews this project’s conversations, decisions, tasks and memory. You review any proposed GitHub report before publication.", cx));
        panel = if let Some(gap) = &card.cadence_gap {
            panel.child(gap_line(gap, "dreaming settings", space, cx))
        } else {
            panel.child(
                div()
                    .text_size(TYPE_BODY)
                    .text_color(muted)
                    .child(card.cadence),
            )
        };
        if card.enabled {
            let (in_space, named) = (space.to_owned(), project.to_owned());
            panel = panel.child(
                h_flex()
                    .gap(SM)
                    .child(
                        div()
                            .flex_1()
                            .child(field(&self.dream_cadence).disabled(disabled)),
                    )
                    .child(
                        button("save-dream-cadence")
                            .icon(AppIcon::Save)
                            .label("Save cadence")
                            .disabled(disabled)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.save_dream_cadence(in_space.clone(), named.clone(), cx);
                            })),
                    ),
            );
        }
        panel
            .children(
                card.last
                    .into_iter()
                    .map(|line| div().text_size(TYPE_BODY).child(line)),
            )
            .children(card.changes.into_iter().map(|change| {
                let (space, project) = (space.to_owned(), project.to_owned());
                let path = change.path;
                let version = change.version;
                let action = if change.deleted { "Deleted" } else { "Wrote" };
                let label = if version > 1 {
                    format!("{action} {path} · v{} → v{version}", version - 1)
                } else {
                    format!("{action} {path} · v{version}")
                };
                button(format!("dream-change-{path}-{version}"))
                    .ghost()
                    .label(label.clone())
                    .accessibility_label(format!("Inspect history: {label}"))
                    .tab_stop(true)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.select_memory(&space, &project, &path, cx);
                        this.state.preview_dream_version(&space, &project, version);
                    }))
            }))
            .child(section("Memory check"))
            .children(
                card.findings_gap
                    .as_ref()
                    .map(|gap| gap_line(gap, "memory checks", space, cx)),
            )
            .children(
                card.findings
                    .into_iter()
                    .filter(|_| card.findings_gap.is_none())
                    .map(|line| div().text_size(TYPE_BODY).text_color(muted).child(line)),
            )
    }

    /// Which cheap model, if any, triages each kind of the lead's wakes
    /// before it runs, and on which backend: shown, edited, or set to
    /// follow the level above. A project's (`Some`) follows the space's
    /// default, else the hub's; the space's (`None`) follows the hub's.
    pub(crate) fn triage_card(
        &self,
        space: &str,
        project: Option<&str>,
        archived: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let muted = cx.theme().muted_foreground;
        // Element ids and spoken names for this card's controls.
        let id = project.map_or_else(
            || format!("space-{space}"),
            |project| format!("project-{project}"),
        );
        let whose = project.map_or_else(|| format!("the {space} space"), str::to_owned);
        let mut panel = v_flex()
            .gap(SM)
            .p(MD)
            .bg(cx.theme().muted)
            .rounded(ROW_RADIUS)
            .child(section("Lead wake triage"))
            .children(project.is_none().then(|| {
                div().text_size(TYPE_BODY).text_color(muted).child(
                    "The default for every project in this space. A project can set its own \
                     in its Setup → Team, which replaces this one.",
                )
            }))
            .child(div().text_size(TYPE_BODY).text_color(muted).child(
                "A cheap model can look at a routine, follow-up or notification first and keep \
                 the lead asleep when nothing needs doing; the reason shows under \"Recorded, not \
                 acted on\" and in a routine's run history. \
                 It never acts or messages you. Your messages, answered decisions, task results, \
                 merges, approvals and anything on a task's pull request always wake the lead, \
                 and so does any error or unclear answer. For each kind, choose the backend on \
                 the hub machine and its model; Any backend runs it on the first free one, and a \
                 chosen backend that cannot run when a wake comes wakes the lead. Choose Off to \
                 keep a kind off.",
            ));
        let view = match self.state.triage_view(space, project) {
            Ok(view) => view,
            Err(why) => {
                return panel.child(
                    div()
                        .text_size(TYPE_BODY)
                        .text_color(muted)
                        .child(why.to_owned()),
                );
            }
        };
        let editing = self.state.triage_editor(space, project);
        let drafted = self.state.triage_backends();
        for (index, (label, model)) in view.rows.iter().enumerate() {
            let row = h_flex().gap(SM).w_full().flex_wrap().child(
                div()
                    .w(SHORT_LABEL_WIDTH)
                    .text_size(TYPE_BODY)
                    .font_weight(FontWeight::MEDIUM)
                    .child(*label),
            );
            panel = panel.child(match editing {
                Some(saving) => row
                    .child(self.triage_backend_menu(
                        space,
                        index,
                        label,
                        drafted[index],
                        view.backends.as_deref(),
                        saving,
                        cx,
                    ))
                    .child(super::agent_edit::model_picker(
                        self,
                        space,
                        &format!("triage-{index}"),
                        drafted[index],
                        (&format!("{label} triage"), false),
                        ("Off", saving),
                        &self.triage_inputs[index],
                        cx,
                    )),
                None => row.child(div().text_size(TYPE_BODY).child(model.clone())),
            });
        }
        if editing.is_some() && view.backends.is_none() {
            panel = panel.child(meta(
                "This hub predates choosing a triage backend: models run on its first free \
                 backend until it is updated.",
                cx,
            ));
        }
        panel = panel.child(meta(view.source, cx));
        let (in_space, named) = (space.to_owned(), project.map(str::to_owned));
        let controls = match editing {
            Some(saving) => h_flex()
                .gap(SM)
                .child(
                    button(SharedString::from(format!("save-triage-{id}")))
                        .small()
                        .primary()
                        .disabled(saving)
                        .icon(AppIcon::Save)
                        .label(if saving { "Saving…" } else { "Save triage" })
                        .accessibility_label(format!("Save lead wake triage for {whose}"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.save_triage(in_space.clone(), named.clone(), false, cx);
                        })),
                )
                .child(
                    button("keep-triage")
                        .small()
                        .ghost()
                        .disabled(saving)
                        .icon(AppIcon::X)
                        .label("Cancel")
                        .accessibility_label("Cancel lead wake triage edit")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.keep_triage();
                            cx.notify();
                        })),
                ),
            None => {
                let (follow_space, follow_named) = (space.to_owned(), project.map(str::to_owned));
                let follows = if view.follow == "Follow space default" {
                    "the space's default"
                } else {
                    "the hub's"
                };
                h_flex()
                    .gap(SM)
                    .child(
                        button(SharedString::from(format!("edit-triage-{id}")))
                            .small()
                            .outline()
                            .icon(AppIcon::Pencil)
                            .label("Edit triage")
                            .disabled(archived || !self.state.can_edit_triage())
                            .accessibility_label(format!("Edit lead wake triage for {whose}"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if let Some(values) =
                                    this.state.edit_triage(&in_space, named.as_deref())
                                {
                                    for (input, value) in this.triage_inputs.iter().zip(values) {
                                        input.update(cx, |input, cx| {
                                            input.set_value(value, window, cx);
                                        });
                                    }
                                    if this.state.models(&in_space).is_none() {
                                        this.sync_models(in_space.clone(), cx);
                                    }
                                    cx.notify();
                                }
                            })),
                    )
                    .children(view.own.then(|| {
                        button(SharedString::from(format!("follow-triage-{id}")))
                            .small()
                            .ghost()
                            .label(view.follow)
                            .disabled(archived || !self.state.can_edit_triage())
                            .accessibility_label(format!(
                                "Make {whose} follow {follows} lead wake triage"
                            ))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.save_triage(
                                    follow_space.clone(),
                                    follow_named.clone(),
                                    true,
                                    cx,
                                );
                            }))
                    }))
            }
        };
        panel.child(controls)
    }

    /// One triage row's backend menu: Any backend and each backend the hub
    /// machine can run, plus a saved one it cannot run now so the row
    /// still shows it. Picking a backend clears a model only another
    /// backend lists.
    #[allow(
        clippy::too_many_arguments,
        reason = "the row, its draft and what the hub offers"
    )]
    fn triage_backend_menu(
        &self,
        space: &str,
        row: usize,
        label: &str,
        picked: Option<BackendKind>,
        offered: Option<&[BackendKind]>,
        saving: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let current: SharedString = picked.map_or("Any backend", BackendKind::as_str).into();
        let mut choices: Vec<Option<BackendKind>> = vec![None];
        choices.extend(offered.unwrap_or_default().iter().copied().map(Some));
        if picked.is_some() && !choices.contains(&picked) {
            choices.push(picked);
        }
        let view = cx.entity().downgrade();
        let space = space.to_owned();
        button(SharedString::from(format!("triage-{row}-backend")))
            .outline()
            .label(current.clone())
            .dropdown_caret(true)
            .disabled(saving || offered.is_none())
            .accessibility_label(format!("{label} triage backend, {current}"))
            .dropdown_menu(move |mut menu, _, _| {
                for choice in &choices {
                    let (view, choice, space) = (view.clone(), *choice, space.clone());
                    menu = menu.item(
                        PopupMenuItem::new(choice.map_or("Any backend", BackendKind::as_str))
                            .checked(choice == picked)
                            .on_click(move |_, window, cx| {
                                let _ = view.update(cx, |this, cx| {
                                    this.state.pick_triage_backend(row, choice);
                                    let input = &this.triage_inputs[row];
                                    let model = input.read(cx).value().to_string();
                                    if let Some(backend) = choice
                                        && threadlane_desktop::model_belongs_elsewhere(
                                            this.state.models(&space),
                                            backend,
                                            &model,
                                        )
                                        .is_some()
                                    {
                                        input.update(cx, |input, cx| {
                                            input.set_value("", window, cx);
                                        });
                                    }
                                    cx.notify();
                                });
                            }),
                    );
                }
                menu
            })
    }

    /// The project's mode and each assigned agent's on/off, own mode, and
    /// permissions.
    fn agents_tab(&self, space: &str, project: &str, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let card = self.state.ceiling_card(space, project);
        let archived = self.state.is_archived(space, project);
        let (at_space, at_project, choices) =
            (space.to_owned(), project.to_owned(), card.choices.clone());
        let ceiling = mode_control(format!("ceiling-{project}"), &card.choices).on_click(
            cx.listener(move |this, clicked: &Vec<usize>, window, cx| {
                if let Some(mode) = unlocked(&choices, clicked) {
                    this.confirm_action(
                        Consequence::SetCeiling(at_space.clone(), Some(at_project.clone()), mode),
                        window,
                        cx,
                    );
                }
            }),
        );
        let mut rows = v_flex()
            .w_full()
            .max_w(READING_WIDTH)
            .mx_auto()
            .gap(MD)
            .child(
                h_flex()
                    .gap(LG)
                    .p(MD)
                    .justify_between()
                    .flex_wrap()
                    .bg(cx.theme().muted)
                    .rounded(ROW_RADIUS)
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w(rems(14.))
                            .gap(XS)
                            .child(section("Project mode"))
                            .child(
                                div()
                                    .text_size(TYPE_BODY)
                                    .text_color(muted)
                                    .child(card.note.clone()),
                            ),
                    )
                    .child(ceiling.disabled(archived)),
            )
            .children(locked_note(&card.choices, muted));
        rows = rows.child(self.triage_card(space, Some(project), archived, cx));
        let gap = self.state.project_gap(space, project, Part::Bindings);
        let agents = self.state.agent_rows(space, project);
        let team = Screen::Agents(Some(space.to_owned()));
        let add = (!archived && gap.is_none())
            .then(|| self.add_project_agent(space, project, &agents, cx))
            .flatten();
        rows = rows.child(
            h_flex()
                .justify_between()
                .flex_wrap()
                .gap(SM)
                .child(
                    section("Assigned agents")
                        .children(gap.is_none().then(|| count(agents.len(), cx)).flatten()),
                )
                .child(
                    h_flex()
                        .gap(SM)
                        .flex_wrap()
                        .child(
                            button("project-space-team")
                                .small()
                                .ghost()
                                .label("Space team")
                                .on_click(
                                    cx.listener(move |this, _, _, cx| this.go(team.clone(), cx)),
                                ),
                        )
                        .children(add),
                ),
        );
        if let Some(gap) = &gap {
            rows = rows.child(gap_line(gap, "agents", space, cx));
        } else if agents.is_empty() {
            rows = rows.child(empty(EmptyRegion::ProjectAgents, cx));
        }
        for row in agents {
            let agent = row.agent.clone();
            let (in_space, in_project, named, choices) = (
                space.to_owned(),
                project.to_owned(),
                agent.clone(),
                row.choices.clone(),
            );
            let own_control = mode_control(format!("mode-{agent}"), &row.choices).on_click(
                cx.listener(move |this, clicked: &Vec<usize>, _, cx| {
                    if let Some(mode) = unlocked(&choices, clicked) {
                        this.set_mode(
                            in_space.clone(),
                            in_project.clone(),
                            named.clone(),
                            Some(mode),
                            cx,
                        );
                    }
                }),
            );
            let (in_space, in_project, named) =
                (space.to_owned(), project.to_owned(), agent.clone());
            // On follows the project; Off is the agent's own.
            let on = Switch::new(SharedString::from(format!("on-{agent}")))
                .label("On")
                .accessibility_label(format!("{agent} on in this project"))
                .checked(row.own != Some(Mode::Off))
                .disabled(archived)
                .on_click(cx.listener(move |this, checked: &bool, _, cx| {
                    let mode = (!*checked).then_some(Mode::Off);
                    this.set_mode(
                        in_space.clone(),
                        in_project.clone(),
                        named.clone(),
                        mode,
                        cx,
                    );
                }));
            let (in_space, in_project, named) =
                (space.to_owned(), project.to_owned(), agent.clone());
            let own: Option<AnyElement> = match row.own {
                Some(Mode::Off) => None,
                Some(mode) => Some(
                    h_flex()
                        .gap(SM)
                        .child(meta(format!("Own mode · {}", mode_name(mode)), cx))
                        .child(
                            button(SharedString::from(format!("follow-{agent}")))
                                .small()
                                .ghost()
                                .label("Follow project")
                                .disabled(archived)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.set_mode(
                                        in_space.clone(),
                                        in_project.clone(),
                                        named.clone(),
                                        None,
                                        cx,
                                    );
                                })),
                        )
                        .into_any_element(),
                ),
                None => Some(
                    h_flex()
                        .gap(SM)
                        .child(meta("Follows project", cx))
                        .child(
                            button(SharedString::from(format!("own-mode-{agent}")))
                                .small()
                                .ghost()
                                .label("Set own mode…")
                                .selected(row.own_open)
                                .disabled(archived)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.state.toggle_own_mode(&in_space, &in_project, &named);
                                    cx.notify();
                                })),
                        )
                        .into_any_element(),
                ),
            };
            let (toggle_space, toggle_project, toggle_agent) =
                (space.to_owned(), project.to_owned(), agent.clone());
            let expand = button(SharedString::from(format!("expand-{agent}")))
                .small()
                .ghost()
                .icon(if row.open {
                    AppIcon::ChevronDown
                } else {
                    AppIcon::ChevronRight
                })
                .label("Permissions")
                .selected(row.open)
                .accessibility_label(format!(
                    "{} permissions for {agent}",
                    if row.open { "Hide" } else { "Show" }
                ))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.state
                        .toggle_agent(&toggle_space, &toggle_project, &toggle_agent);
                    cx.notify();
                }));
            let role = if row.is_lead {
                Some("Project lead".to_owned())
            } else {
                (!agent.eq_ignore_ascii_case(&row.role)).then_some(row.role)
            };
            let above_ceiling = row
                .choices
                .iter()
                .any(|choice| choice.selected && choice.locked.is_some());
            rows = rows.child(
                v_flex()
                    .gap(SM)
                    .py(SM)
                    .border_t_1()
                    .border_color(cx.theme().border)
                    .child(
                        h_flex()
                            .gap(SM)
                            .justify_between()
                            .flex_wrap()
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_32()
                                    .child(
                                        div()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(agent.clone()),
                                    )
                                    .children(role.map(|role| meta(role, cx))),
                            )
                            .children(own)
                            .child(on),
                    )
                    .children(row.own_open.then(|| own_control.disabled(archived)))
                    .children(
                        above_ceiling
                            .then(|| locked_note(&row.choices, muted))
                            .flatten(),
                    )
                    // Below the row, so its right side holds only the mode
                    // and the switch; the permissions open under it.
                    .child(div().self_start().ml(-SM).child(expand))
                    .children(
                        row.open
                            .then(|| self.may_do(space, project, &agent, cx))
                            .flatten(),
                    ),
            );
        }
        v_flex()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .w_full()
            .overflow_y_scrollbar()
            .id("project-team")
            .child(div().w_full().pr(SCROLLBAR_GUTTER).pb_4().child(rows))
            .into_any_element()
    }

    fn add_project_agent(
        &self,
        space: &str,
        project: &str,
        assigned: &[threadlane_desktop::AgentRow],
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let available: Vec<_> = self
            .state
            .space(space)?
            .agents
            .iter()
            .filter(|agent| !assigned.iter().any(|row| row.agent == agent.name))
            .map(|agent| agent.name.clone())
            .collect();
        if available.is_empty() {
            return None;
        }
        let view = cx.entity().downgrade();
        let (space, project) = (space.to_owned(), project.to_owned());
        Some(
            button("project-add-agent")
                .small()
                .icon(AppIcon::UserPlus)
                .label("Add agent")
                .dropdown_caret(true)
                .dropdown_menu(move |mut menu, _, _| {
                    // A new agent follows the project's mode.
                    for agent in &available {
                        let (space, project, agent, view) =
                            (space.clone(), project.clone(), agent.clone(), view.clone());
                        menu = menu.item(PopupMenuItem::new(agent.clone()).on_click(
                            move |_, _, cx| {
                                let _ = view.update(cx, |this, cx| {
                                    this.set_mode(
                                        space.clone(),
                                        project.clone(),
                                        agent.clone(),
                                        None,
                                        cx,
                                    );
                                });
                            },
                        ));
                    }
                    menu
                })
                .into_any_element(),
        )
    }

    /// The expanded part of `agent`'s row: the matrix as plain statements,
    /// the rows that can change as dropdowns, and its standing rules.
    fn may_do(
        &self,
        space: &str,
        project: &str,
        agent: &str,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let muted = cx.theme().muted_foreground;
        let may = self.state.may_do(space, project, agent)?;
        let archived = self.state.is_archived(space, project);
        let view = cx.entity().downgrade();
        let mut statements = v_flex()
            .gap(XS)
            .flex_1()
            .min_w_0()
            .child(section(may.title.clone()));
        for (index, statement) in may.statements.into_iter().enumerate() {
            let cell: AnyElement = match statement.tier {
                Some(tier) if !archived && !statement.choices.is_empty() => {
                    let (space, project, agent, view) = (
                        space.to_owned(),
                        project.to_owned(),
                        agent.to_owned(),
                        view.clone(),
                    );
                    let choices = statement.choices.clone();
                    button(SharedString::from(format!("cell-{agent}-{index}")))
                        .small()
                        .label(statement.cell.clone())
                        .dropdown_caret(true)
                        .accessibility_label(format!(
                            "{}: {}. Change it",
                            statement.what, statement.cell
                        ))
                        .dropdown_menu(move |mut menu, _, _| {
                            for choice in &choices {
                                let (space, project, agent, view, cell) = (
                                    space.clone(),
                                    project.clone(),
                                    agent.clone(),
                                    view.clone(),
                                    choice.cell,
                                );
                                menu = menu.item(
                                    PopupMenuItem::new(choice.label.clone())
                                        .checked(choice.selected)
                                        .on_click(move |_, _, cx| {
                                            let _gone = view.update(cx, |this, cx| {
                                                this.set_override(
                                                    space.clone(),
                                                    project.clone(),
                                                    agent.clone(),
                                                    tier,
                                                    cell,
                                                    cx,
                                                );
                                            });
                                        }),
                                );
                            }
                            menu
                        })
                        .into_any_element()
                }
                _ => div()
                    .text_size(TYPE_BODY)
                    .child(statement.cell.clone())
                    .into_any_element(),
            };
            statements = statements.child(
                h_flex()
                    .gap(MD)
                    .justify_between()
                    .child(
                        v_flex()
                            .min_w_0()
                            .child(div().text_size(TYPE_BODY).child(statement.what))
                            .child(
                                div()
                                    .text_size(TYPE_META)
                                    .text_color(muted)
                                    .child(statement.examples),
                            ),
                    )
                    .child(cell),
            );
        }
        let mut rules = v_flex()
            .gap(XS)
            .w(RULES_WIDTH)
            .max_w_full()
            .flex_none()
            .child(section(may.rules_title.clone()));
        match may.rules {
            Err(gap) => rules = rules.child(gap_line(&gap, "standing rules", space, cx)),
            Ok(listed) if listed.is_empty() => {
                rules = rules.child(empty(EmptyRegion::Rules, cx));
            }
            Ok(listed) => {
                for rule in listed {
                    let (space_revoke, id) = (space.to_owned(), rule.id);
                    let actions = button(SharedString::from(format!("revoke-{}", rule.id)))
                        .ghost()
                        .small()
                        .icon(AppIcon::ShieldOff)
                        .label("Revoke…")
                        .accessibility_label(format!("Revoke {}", rule.allows))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.confirm_action(
                                Consequence::RevokeRule(space_revoke.clone(), id),
                                window,
                                cx,
                            );
                        }));
                    rules = rules.child(
                        v_flex()
                            .gap(XS)
                            .p(SM)
                            .bg(cx.theme().background)
                            .rounded(ROW_RADIUS)
                            .child(
                                h_flex()
                                    .gap(SM)
                                    .justify_between()
                                    .child(
                                        div()
                                            .min_w_0()
                                            .text_size(TYPE_BODY)
                                            .child(rule.allows.clone()),
                                    )
                                    .children((!archived).then_some(actions)),
                            )
                            .child(
                                div()
                                    .text_size(TYPE_META)
                                    .text_color(muted)
                                    .child(rule.from.clone()),
                            ),
                    );
                }
            }
        }
        rules = rules.child(
            div()
                .pt(SM)
                .text_size(TYPE_BODY)
                .text_color(muted)
                .child(may.tainted),
        );
        Some(
            h_flex()
                .items_start()
                .flex_wrap()
                .gap(LG)
                .p(MD)
                .bg(cx.theme().muted)
                .rounded(ROW_RADIUS)
                .child(statements)
                .child(rules),
        )
    }
}

/// A segmented mode control: the locked positions struck through, not
/// clickable, and named with why.
fn mode_control(id: String, choices: &[ModeChoice]) -> ButtonGroup {
    ButtonGroup::new(SharedString::from(id.clone()))
        .outline()
        .compact()
        .children(choices.iter().map(|choice| {
            let button = button(SharedString::from(format!("{id}-{}", choice.mode)))
                .selected(choice.selected);
            match &choice.locked {
                None => button.label(choice.label),
                // A stored mode above the ceiling stays shown as selected.
                Some(why) => button
                    .disabled(!choice.selected)
                    .tooltip(why.clone())
                    .accessibility_label(format!("{}, locked: {why}", choice.label))
                    .child(div().line_through().child(choice.label)),
            }
        }))
}

/// The mode of the clicked position, unless it is locked.
fn unlocked(choices: &[ModeChoice], clicked: &[usize]) -> Option<Mode> {
    let choice = choices.get(*clicked.first()?)?;
    choice.locked.is_none().then_some(choice.mode)
}

/// `Autonomous is locked: above this project's ceiling, On request.`, for
/// the locked positions of a control, if any.
fn locked_note(choices: &[ModeChoice], muted: Hsla) -> Option<Div> {
    let locked: Vec<&ModeChoice> = choices.iter().filter(|c| c.locked.is_some()).collect();
    let why = locked.first()?.locked.clone()?;
    let names: Vec<&str> = locked.iter().map(|choice| choice.label).collect();
    let verb = if names.len() == 1 { "is" } else { "are" };
    Some(div().text_size(TYPE_META).text_color(muted).child(
        match locked.iter().find(|choice| choice.selected) {
            Some(set) => format!(
                "Set to {}, which is above what is allowed here, so it acts at the limit. {} \
                     {verb} unavailable. {why}.",
                set.label,
                names.join(" and ")
            ),
            None => format!("{} {verb} unavailable. {why}.", names.join(" and ")),
        },
    ))
}

/// How the mode control names `mode`.
pub(super) fn mode_name(mode: Mode) -> &'static str {
    MODES
        .iter()
        .find(|(known, _)| *known == mode)
        .map_or("?", |(_, label)| label)
}

impl Desktop {
    /// The "New task" form (wireframe 2, note 3): title, goal, the agent
    /// that does it, its repositories, and the tasks it waits for.
    fn show_new_task_form(
        &mut self,
        space: &str,
        project: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.state.open_task_form(space, project, true);
        self.load_space_skills(space.to_owned(), cx);
        self.task_form_return_focus = window.focused(cx);
        let target = self.screen.clone();
        let view = cx.entity().downgrade();
        let (space, project) = (space.to_owned(), project.to_owned());
        window.on_next_frame(move |window, cx| {
            let _gone = view.update(cx, |this, cx| {
                if this.screen == target
                    && this.state.task_form(&space, &project).is_some()
                    && !this.state.is_archived(&space, &project)
                {
                    this.task_goal.focus_handle(cx).focus(window, cx);
                }
            });
        });
        cx.notify();
    }

    /// Quick create (`C`, or "New task…" in the palette): the new task
    /// form of the project you are in, or of the space's chat project.
    pub(crate) fn quick_create(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let here = match &self.screen {
            Screen::Project { space, project, .. } => Some((space.clone(), project.clone())),
            Screen::Task { space, task } => self
                .state
                .task(space, *task)
                .map(|detail| (space.clone(), detail.summary.project.clone())),
            _ => None,
        };
        let target = self
            .state
            .quick_create_target(here.as_ref().map(|(s, p)| (s.as_str(), p.as_str())));
        let Some((space, project)) = target else {
            self.state.report(threadlane_desktop::Activity::Failed(
                "Pair a space before creating a task.".to_owned(),
            ));
            cx.notify();
            return;
        };
        self.go(
            Screen::Project {
                space: space.clone(),
                project: project.clone(),
                tab: Tab::Tasks,
            },
            cx,
        );
        self.show_new_task_form(&space, &project, window, cx);
    }

    pub(crate) fn hide_new_task_form(
        &mut self,
        space: &str,
        project: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.restore_new_task_focus(window, cx);
        self.state.open_task_form(space, project, false);
        cx.notify();
    }

    pub(crate) fn restore_new_task_focus(&mut self, window: &mut Window, cx: &mut App) {
        let return_to = self.task_form_return_focus.take();
        if self.task_form_focus.contains_focused(window, cx) {
            return_to
                .filter(|focus| self.keyboard_focus.contains(focus, window))
                .unwrap_or_else(|| self.keyboard_focus.clone())
                .focus(window, cx);
        }
    }

    fn task_form(&self, space: &str, project: &str, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let Some(form) = self.state.task_form(space, project) else {
            return div().into_any_element();
        };
        let label = |text: &'static str| {
            div()
                .w(SHORT_LABEL_WIDTH)
                .text_size(TYPE_BODY)
                .text_color(muted)
                .child(text)
        };
        let agents = self.state.task_agents(space, project);
        let agent_row = if agents.is_empty() {
            div()
                .text_size(TYPE_BODY)
                .text_color(muted)
                .child("Turn on an agent in the Team tab to assign this task.")
        } else {
            let mut row = h_flex().gap(XS).flex_wrap();
            if self.state.can_assign_project_team(space, project) {
                row = row.child(
                    button("task-agent-project-team")
                        .small()
                        .label("Project team")
                        .selected(form.team)
                        .tooltip("Let the project lead coordinate enabled specialists")
                        .accessibility_label(
                            "Project team: Let the project lead coordinate enabled specialists",
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            let form = this.state.task_form_mut();
                            form.team = true;
                            form.agent = None;
                            form.draft_pr = false;
                            cx.notify();
                        })),
                );
            }
            for agent in agents {
                let picked = form.agent.as_deref() == Some(agent.as_str());
                let chosen = agent.clone();
                row = row.child(
                    button(SharedString::from(format!("task-agent-{agent}")))
                        .small()
                        .label(agent)
                        .selected(picked)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let form = this.state.task_form_mut();
                            form.team = false;
                            form.agent = Some(chosen.clone());
                            cx.notify();
                        })),
                );
            }
            row
        };
        let mut repositories = h_flex().gap(XS).flex_wrap();
        let names = self.state.task_repositories(space, project);
        if names.is_empty() {
            repositories = repositories.child(
                div()
                    .text_size(TYPE_BODY)
                    .text_color(muted)
                    .child("None registered; it works without one."),
            );
        }
        for name in names {
            let picked = form.repositories.contains(&name);
            let toggled = name.clone();
            repositories = repositories.child(
                button(SharedString::from(format!("task-repository-{name}")))
                    .small()
                    .label(name)
                    .selected(picked)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.state.task_form_mut().toggle_repository(&toggled);
                        cx.notify();
                    })),
            );
        }
        let mut waits = h_flex().gap(XS).flex_wrap();
        let open = self.state.task_dependencies(space, project);
        if open.is_empty() {
            waits = waits.child(
                div()
                    .text_size(TYPE_BODY)
                    .text_color(muted)
                    .child("No open tasks."),
            );
        }
        for (id, name) in open {
            let picked = form.depends_on.contains(&id);
            waits = waits.child(
                button(SharedString::from(format!("task-waits-{id}")))
                    .small()
                    .label(name)
                    .selected(picked)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.state.task_form_mut().toggle_dependency(id);
                        cx.notify();
                    })),
            );
        }
        let inherited_playbooks: Vec<String> = form
            .agent
            .as_deref()
            .and_then(|name| {
                self.state
                    .space(space)?
                    .agents
                    .iter()
                    .find(|a| a.name == name)
                    .map(|a| a.playbooks.clone())
            })
            .unwrap_or_default();
        let space_skills = self.state.space_skills(space);
        let skills_row = if space_skills.is_empty() && inherited_playbooks.is_empty() {
            div()
                .text_size(TYPE_BODY)
                .text_color(muted)
                .child("No space skills yet.")
        } else {
            let mut row = h_flex().gap(XS).flex_wrap();
            for slug in &inherited_playbooks {
                let title = space_skills
                    .iter()
                    .find(|s| &s.slug == slug)
                    .map_or_else(|| slug.clone(), |s| s.title.clone());
                row = row.child(
                    Tag::secondary()
                        .small()
                        .rounded(BADGE_RADIUS)
                        .text_size(TYPE_META)
                        .child(format!("{title} (from agent)")),
                );
            }
            for skill in space_skills {
                if inherited_playbooks.iter().any(|s| s == &skill.slug) {
                    continue;
                }
                let slug = skill.slug.clone();
                let picked = form.playbooks.contains(&slug);
                row = row.child(
                    button(SharedString::from(format!("task-playbook-{slug}")))
                        .small()
                        .label(skill.title.clone())
                        .selected(picked)
                        .tooltip(format!("Attach /skill:{slug} to this task"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.state.task_form_mut().toggle_playbook(&slug);
                            cx.notify();
                        })),
                );
            }
            row
        };
        let mut projects = h_flex().gap(XS).flex_wrap();
        for name in self
            .state
            .space(space)
            .map(|known| {
                known
                    .active_projects()
                    .map(|p| p.name.clone())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
        {
            let (in_space, other) = (space.to_owned(), name.clone());
            projects = projects.child(
                button(SharedString::from(format!("task-project-{name}")))
                    .small()
                    .label(name.clone())
                    .selected(name == project)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.go(
                            Screen::Project {
                                space: in_space.clone(),
                                project: other.clone(),
                                tab: Tab::Tasks,
                            },
                            cx,
                        );
                        this.show_new_task_form(&in_space, &other, window, cx);
                    })),
            );
        }
        let (in_space, named) = (space.to_owned(), project.to_owned());
        let (close_space, close_project) = (space.to_owned(), project.to_owned());
        v_flex()
            .id("new-task-form")
            .track_focus(&self.task_form_focus)
            .gap(SM)
            .p(MD)
            .border_1()
            .border_color(cx.theme().border)
            .rounded(ROW_RADIUS)
            .child(section("New task"))
            .child(h_flex().gap(SM).child(label("Project")).child(projects))
            .child(
                v_flex()
                    .gap(XS)
                    .child(meta("Prompt", cx))
                    .child(field(&self.task_goal).aria_label("Prompt: what the task should do")),
            )
            .child(
                v_flex()
                    .gap(XS)
                    .child(meta("Title (optional, from the prompt's first line)", cx))
                    .child(field(&self.task_title).aria_label("Title")),
            )
            .child(h_flex().gap(SM).child(label("Assign to")).child(agent_row))
            .child(
                h_flex()
                    .gap(SM)
                    .child(label("Repositories"))
                    .child(repositories),
            )
            .child(h_flex().gap(SM).child(label("Waits for")).child(waits))
            .child(h_flex().gap(SM).child(label("Skills")).child(skills_row))
            .when(!form.team, |el| {
                el.child(
                    h_flex().gap(SM).child(label("When done")).child(
                        button("task-draft-pr")
                            .small()
                            .label("Open a draft pull request")
                            .selected(form.draft_pr)
                            .on_click(cx.listener(|this, _, _, cx| {
                                let form = this.state.task_form_mut();
                                form.draft_pr = !form.draft_pr;
                                cx.notify();
                            })),
                    ),
                )
            })
            .child(
                div()
                    .text_size(TYPE_META)
                    .text_color(muted)
                    .child(if form.team {
                        "The lead delegates to specialists and reports back on this task."
                    } else {
                        "Creates a task directly and assigns it to the selected agent."
                    }),
            )
            .child(
                h_flex()
                    .gap(SM)
                    .child(
                        button("task-create")
                            .primary()
                            .icon(AppIcon::ListPlus)
                            .label("Create task")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.create_task(in_space.clone(), named.clone(), window, cx);
                            })),
                    )
                    .child(
                        button("task-close")
                            .icon(AppIcon::X)
                            .label("Cancel")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.hide_new_task_form(&close_space, &close_project, window, cx);
                            })),
                    ),
            )
            .into_any_element()
    }

    /// Select a checkout or enter its clone details manually.
    fn repository_form(&self, space: &str, project: &str, cx: &mut Context<Self>) -> AnyElement {
        let (in_space, named) = (space.to_owned(), project.to_owned());
        if !self.state.repository_form_open(space, project) {
            return button("add-repository")
                .small()
                .ghost()
                .self_start()
                .tab_stop(true)
                .icon(AppIcon::GitFork)
                .label("Add repository")
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.reset_repository_form();
                    this.state.open_repository_form(&in_space, &named, true);
                    cx.notify();
                }))
                .into_any_element();
        }
        let (close_space, close_project) = (space.to_owned(), project.to_owned());
        let (pick_space, pick_project) = (space.to_owned(), project.to_owned());
        v_flex()
            .gap(SM)
            .child(
                button("repository-folder")
                    .small()
                    .self_start()
                    .icon(AppIcon::FolderOpen)
                    .tab_stop(true)
                    .label("Choose repository folder…")
                    .disabled(self.repository_picking.is_some())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.choose_repository_folder(
                            pick_space.clone(),
                            pick_project.clone(),
                            window,
                            cx,
                        );
                    })),
            )
            .child(
                div()
                    .text_size(TYPE_META)
                    .text_color(cx.theme().muted_foreground)
                    .child(self.repository_hint.clone().unwrap_or_else(|| {
                        "Choose a Git checkout or enter its details below.".into()
                    })),
            )
            .children(
                [
                    ("Name in project", &self.repository_name),
                    ("Clone URL or path on hub", &self.repository_remote),
                    ("Default branch", &self.repository_branch),
                ]
                .into_iter()
                .map(|(title, input)| {
                    v_flex()
                        .gap(XS)
                        .child(meta(title, cx))
                        .child(field(input).disabled(self.repository_picking.is_some()))
                }),
            )
            .child(
                div()
                    .text_size(TYPE_META)
                    .text_color(cx.theme().muted_foreground)
                    .child(
                        "Every other paired space is checked first: a repository belongs to one.",
                    ),
            )
            .child(
                h_flex()
                    .gap(SM)
                    .child(
                        button("repository-add")
                            .small()
                            .primary()
                            .icon(AppIcon::GitFork)
                            .label("Add")
                            .disabled(self.repository_picking.is_some())
                            .accessibility_label("Add repository")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.add_repository(in_space.clone(), named.clone(), cx);
                            })),
                    )
                    .child(
                        button("repository-close")
                            .small()
                            .icon(AppIcon::X)
                            .label("Cancel")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.reset_repository_form();
                                this.state.open_repository_form(
                                    &close_space,
                                    &close_project,
                                    false,
                                );
                                cx.notify();
                            })),
                    ),
            )
            .into_any_element()
    }

    /// "Recorded, not acted on (N)", collapsed until clicked: what arrived
    /// that no one asked for, so no run started.
    fn recorded_section(
        &self,
        space: &str,
        project: &str,
        recorded: threadlane_desktop::Recorded,
        cx: &mut Context<Self>,
    ) -> Div {
        let muted = cx.theme().muted_foreground;
        let (in_space, named) = (space.to_owned(), project.to_owned());
        let mut part = v_flex().gap(XS).pt(SM).child(
            button("recorded-toggle")
                .ghost()
                .small()
                .self_start()
                .tab_stop(true)
                .icon(if recorded.open {
                    AppIcon::ChevronDown
                } else {
                    AppIcon::ChevronRight
                })
                .label(recorded.title)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.state.toggle_recorded(&in_space, &named);
                    cx.notify();
                })),
        );
        if recorded.open {
            part = part.child(
                div()
                    .text_size(TYPE_META)
                    .text_color(muted)
                    .child("These arrived, but no one asked for the work, so no run started."),
            );
            for row in recorded.rows {
                part = part.child(
                    h_flex()
                        .gap(SM)
                        .items_start()
                        .text_size(TYPE_BODY)
                        .child(
                            div()
                                .w(TIMESTAMP_WIDTH)
                                .flex_none()
                                .text_right()
                                .text_color(muted)
                                .child(format!("{} · {}", row.time, row.source)),
                        )
                        .child(div().min_w_0().child(row.text)),
                );
            }
            if let Some(more) = recorded.more {
                part = part.child(div().text_size(TYPE_META).text_color(muted).child(more));
            }
        }
        part
    }
}

/// Strips internal relay boilerplate ("The lead of <p> replied to your ask (event N): ")
/// and collapses whitespace into a clean single-line preview for collapsed handoff cards.
fn handoff_preview(text: &str) -> String {
    let trimmed = text.trim();
    let body = trimmed
        .strip_prefix("The lead of ")
        .and_then(|rest| rest.split_once("): "))
        .map_or(trimmed, |(_, tail)| tail.trim_start());
    let first_line = body
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or(trimmed);
    first_line.to_owned()
}

/// The three places of a project: talk to its lead, see its work, set it up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ProjectPlace {
    Conversation,
    Work,
    Setup,
}

/// The pages under Setup, in the order its segmented bar shows them.
const SETUP_TABS: [Tab; 4] = [Tab::Team, Tab::Routines, Tab::Memory, Tab::Setup];

impl ProjectPlace {
    const ALL: [Self; 3] = [Self::Conversation, Self::Work, Self::Setup];

    fn of(tab: Tab) -> Self {
        match tab {
            Tab::Conversation => Self::Conversation,
            Tab::Tasks => Self::Work,
            Tab::Team | Tab::Routines | Tab::Memory | Tab::Setup => Self::Setup,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Conversation => "Conversation",
            Self::Work => "Work",
            Self::Setup => "Setup",
        }
    }

    fn tooltip(self) -> &'static str {
        match self {
            Self::Conversation => "Conversation with the lead",
            Self::Work => "Work: board, list and graph of its tasks",
            Self::Setup => {
                "Setup: team, routines, memory, repositories, reference links and machines"
            }
        }
    }

    fn icon(self) -> AppIcon {
        match self {
            Self::Conversation => AppIcon::MessagesSquare,
            Self::Work => AppIcon::Columns3,
            Self::Setup => AppIcon::SlidersHorizontal,
        }
    }

    /// The page a click on this place opens.
    fn first_tab(self) -> Tab {
        match self {
            Self::Conversation => Tab::Conversation,
            Self::Work => Tab::Tasks,
            Self::Setup => SETUP_TABS[0],
        }
    }
}

/// A Setup page's name on the segmented bar.
fn setup_label(tab: Tab) -> &'static str {
    match tab {
        Tab::Setup => "Repositories, links and machines",
        other => other.label(),
    }
}

/// Task ids such as `T-0004` in `text`, each once, in the order said.
fn task_ids_in(text: &str) -> Vec<TaskId> {
    let mut found = Vec::new();
    for word in text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-')) {
        let Some(digits) = word.strip_prefix("T-") else {
            continue;
        };
        if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        if let Some(id) = TaskId::parse(word)
            && !found.contains(&id)
        {
            found.push(id);
        }
    }
    found
}

impl Desktop {
    /// "2 running · 1 in review · 1 needs you · 3 done" for a project's
    /// header, from its tasks; nothing when it has none.
    fn work_summary(&self, space: &str, project: &str, cx: &App) -> Option<Div> {
        let counts = work_counts(&self.state.project(space, project)?.tasks);
        let parts: Vec<_> = [
            (counts.running, "running", Status::Running),
            (counts.in_review, "in review", Status::Running),
            (counts.needs_you, "needs you", Status::Waiting),
            (counts.failed, "failed", Status::Failed),
            (counts.done, "done", Status::Done),
        ]
        .into_iter()
        .filter(|(count, ..)| *count > 0)
        .collect();
        if parts.is_empty() {
            return None;
        }
        let mut line = h_flex().gap(SM).items_center().text_size(TYPE_BODY);
        for (index, (count, word, status)) in parts.into_iter().enumerate() {
            if index > 0 {
                line = line.child(meta("·", cx));
            }
            let ink = if status == Status::Done {
                cx.theme().muted_foreground
            } else {
                status.text(cx.theme())
            };
            line = line.child(
                div()
                    .text_color(ink)
                    .font_weight(FontWeight::MEDIUM)
                    .child(format!("{count} {word}")),
            );
        }
        Some(line)
    }

    /// The tasks a lead message names, as live rows under it: each shows
    /// where it stands now and opens the task. Tasks already shown as
    /// cards earlier in the same turn are left out (#859).
    fn mentioned_tasks(
        &self,
        space: &str,
        project: &str,
        seq: i64,
        text: &str,
        carded: &[TaskId],
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let tasks = &self.state.project(space, project)?.tasks;
        let named: Vec<_> = task_ids_in(text)
            .into_iter()
            .filter(|id| !carded.contains(id))
            .filter_map(|id| tasks.iter().find(|summary| summary.task.id == id))
            .map(|summary| CardRow {
                id: summary.task.id,
                title: summary.task.title.clone(),
                agent: None,
            })
            .collect();
        if named.is_empty() {
            return None;
        }
        let list = self.task_cards(space, project, &format!("lead-{seq}"), named, cx);
        // Indented under the lead's words, past its avatar.
        Some(div().w_full().pl(rems(1.875)).child(list))
    }

    /// Tasks a lead run created, as native cards where it created them
    /// (#859): live status, the agent, its run's current step and its pull
    /// requests, each opening the task.
    fn acted_tasks(
        &self,
        space: &str,
        project: &str,
        tasks: &[threadlane_desktop::ActedTask],
        time: &str,
        cx: &mut Context<Self>,
    ) -> Div {
        let muted = cx.theme().muted_foreground;
        let count = tasks.len();
        let key = tasks
            .first()
            .map_or_else(String::new, |task| task.id.to_string());
        let rows = tasks
            .iter()
            .map(|task| CardRow {
                id: task.id,
                title: task.title.clone(),
                agent: Some(task.agent.clone()),
            })
            .collect();
        v_flex()
            .w_full()
            .gap(XS)
            .pl(rems(1.875))
            .child(
                h_flex()
                    .w_full()
                    .gap(SM)
                    .items_center()
                    .child(Icon::new(AppIcon::Plus).xsmall().text_color(muted))
                    .child(meta(
                        if count == 1 {
                            "Created a task".to_owned()
                        } else {
                            format!("Created {count} tasks")
                        },
                        cx,
                    ))
                    .child(div().flex_1())
                    .child(meta(time.to_owned(), cx).font_features(TABULAR.clone())),
            )
            .child(self.task_cards(space, project, &format!("acted-{key}"), rows, cx))
    }

    /// Task rows in one framed list: status, id, title, agent and status
    /// badge, then the task's live step while it runs and its pull
    /// requests (state, checks, head commit) as the hub last read them.
    fn task_cards(
        &self,
        space: &str,
        project: &str,
        key: &str,
        rows: Vec<CardRow>,
        cx: &mut Context<Self>,
    ) -> Div {
        let tasks = self
            .state
            .project(space, project)
            .map(|view| view.tasks.as_slice())
            .unwrap_or_default();
        let mut list = v_flex()
            .w_full()
            .rounded(FIELD_RADIUS)
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().group_box)
            .overflow_hidden();
        for (index, row) in rows.into_iter().enumerate() {
            let summary = tasks.iter().find(|summary| summary.task.id == row.id);
            // Pushed live before the task list caught up: it was just queued.
            let label = summary.map_or("Queued", |summary| {
                status_label(summary.task.status, summary.task.waiting_reason.as_deref())
            });
            let status = Status::task(label);
            let step = self
                .state
                .live_task_step(space, row.id)
                .or_else(|| {
                    summary
                        .filter(|summary| summary.running_since.is_some())
                        .and_then(|summary| summary.latest_step.as_ref())
                })
                .map(|step| threadlane_desktop::step_words(&step.description));
            let screen = Screen::Task {
                space: space.to_owned(),
                task: row.id,
            };
            let pulls = self.pull_strip(space, row.id, cx);
            let heads: Vec<String> = self
                .state
                .task_pulls(space, row.id)
                .iter()
                .map(|pull| {
                    format!(
                        "#{} at {}",
                        pull.number,
                        pull.head_sha.get(..7).unwrap_or(&pull.head_sha)
                    )
                })
                .collect();
            let details = (step.is_some() || pulls.is_some()).then(|| {
                v_flex()
                    .w_full()
                    .min_w_0()
                    .gap(XS)
                    .pl(rems(1.25))
                    .children(step.map(|step| meta(step, cx).truncate()))
                    .children(pulls.map(|strip| {
                        strip.child(
                            meta(heads.join(", "), cx)
                                .font_features(TABULAR.clone())
                                .truncate(),
                        )
                    }))
            });
            list = list.child(
                v_flex()
                    .id(SharedString::from(format!("{key}-task-{}", row.id)))
                    .w_full()
                    .min_w_0()
                    .gap(XS)
                    .px(MD)
                    .py(SM)
                    .cursor_pointer()
                    .when(index > 0, |row| {
                        row.border_t_1().border_color(cx.theme().border)
                    })
                    .hover(|row| row.bg(cx.theme().muted))
                    .child(
                        h_flex()
                            .w_full()
                            .min_w_0()
                            .gap(SM)
                            .items_center()
                            .child(status_dot(status, cx))
                            .child(
                                meta(row.id.to_string(), cx)
                                    .flex_none()
                                    .font_features(TABULAR.clone()),
                            )
                            .child(div().flex_1().min_w_0().truncate().child(row.title))
                            .children(row.agent.map(|agent| meta(agent, cx).flex_none()))
                            .child(status_badge(label, status, cx).flex_none()),
                    )
                    .children(details)
                    .on_click(cx.listener(move |this, _, _, cx| this.go(screen.clone(), cx))),
            );
        }
        list
    }
}

/// One row of [`Desktop::task_cards`].
struct CardRow {
    id: TaskId,
    title: String,
    /// Shown for cards of created tasks.
    agent: Option<String>,
}

#[cfg(test)]
mod task_mention_tests {
    use super::task_ids_in;
    use threadlane_core::ids::TaskId;

    #[test]
    fn task_ids_are_found_once_in_order() {
        assert_eq!(
            task_ids_in("I created T-0001, T-0004 and T-0001 again; see t-9 or T-."),
            [TaskId(1), TaskId(4)]
        );
        assert!(task_ids_in("No tasks here, just T-shirts.").is_empty());
    }
}

#[cfg(test)]
mod chat_details_tests {
    use super::{SIDEBAR_WIDTH, chat_details_in_sheet, px};

    #[test]
    fn narrow_chat_uses_drawer_without_changing_global_sidebar() {
        assert!(chat_details_in_sheet(
            px(640.),
            px(16.),
            false,
            SIDEBAR_WIDTH
        ));
        assert!(chat_details_in_sheet(
            px(760.),
            px(16.),
            false,
            SIDEBAR_WIDTH
        ));
        assert!(!chat_details_in_sheet(
            px(760.),
            px(16.),
            true,
            SIDEBAR_WIDTH
        ));
        assert!(!chat_details_in_sheet(
            px(1024.),
            px(16.),
            false,
            SIDEBAR_WIDTH
        ));
        assert!(chat_details_in_sheet(
            px(1024.),
            px(24.),
            false,
            SIDEBAR_WIDTH
        ));
        assert!(chat_details_in_sheet(px(1024.), px(16.), false, px(400.)));
    }
}

#[cfg(test)]
pub(crate) mod lead_presence_ui_tests {
    use std::sync::Arc;

    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{
        AppContext as _, Bounds, Point, ScrollDelta, ScrollWheelEvent, TestAppContext, TouchPhase,
        WindowBounds, WindowOptions, gpui, point, px, size,
    };
    use threadlane_client::{ClientCore, ClientDirs};
    use threadlane_core::client::{ProjectLeadStatus, RunStep};
    use threadlane_core::ids::EventId;
    use threadlane_core::time::{Clock as _, SystemClock, Timestamp};
    use threadlane_desktop::{AWAIT_LEAD_FOR, AppState, LeadPresence, QUIET_AFTER};
    use tokio::sync::{RwLock, mpsc};

    pub(crate) fn test_desktop(
        cx: &mut TestAppContext,
        state: AppState,
        screen: crate::Screen,
    ) -> (
        tempfile::TempDir,
        tokio::runtime::Runtime,
        gpui_kit::WindowHandle<gpui_kit::base::Root>,
        gpui_kit::Entity<crate::Desktop>,
    ) {
        cx.update(gpui_kit::init);
        let dir = tempfile::tempdir().expect("tempdir");
        let core = Arc::new(RwLock::new(
            ClientCore::load(ClientDirs::new(dir.path())).expect("empty client core"),
        ));
        let runtime = tokio::runtime::Runtime::new().expect("tokio runtime");
        let tokio_handle = runtime.handle().clone();
        let (shown, received) = mpsc::unbounded_channel();
        let feed = crate::Feed { shown, received };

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
        (dir, runtime, window, view)
    }

    fn lead_status(
        project: &str,
        running_since: Option<Timestamp>,
        step: Option<(&str, &str, Timestamp)>,
    ) -> ProjectLeadStatus {
        ProjectLeadStatus {
            project: project.to_owned(),
            running_since,
            stopped: false,
            latest_step: step.map(|(kind, description, at)| RunStep {
                kind: kind.to_owned(),
                description: description.to_owned(),
                at,
            }),
        }
    }

    #[gpui_kit::test]
    fn conversation_clock_signature_ticks_only_while_lead_runs_or_awaiting_expires(
        cx: &mut TestAppContext,
    ) {
        let state = AppState::paired(["work"]);
        let screen = crate::Screen::Project {
            space: "work".into(),
            project: "api".into(),
            tab: crate::Tab::Conversation,
        };
        let (_dir, _rt, window, view) = test_desktop(cx, state, screen);
        let base_ms = 1_795_000_000_000i64;
        let ts = |delta_secs: i64| Timestamp::from_millis(base_ms + delta_secs * 1_000);

        // Idle lead: stable across seconds.
        cx.update(|cx| {
            let desktop = view.read(cx);
            assert_eq!(
                desktop.conversation_clock_signature("work", "api", ts(0)),
                desktop.conversation_clock_signature("work", "api", ts(10))
            );
        });

        // Waiting after Send: stable during window, changes at expiry.
        cx.update(|cx| {
            view.update(cx, |this, _| {
                this.state
                    .sent("work", "api", "Hello lead", EventId(1), ts(0));
            });
            let desktop = view.read(cx);
            let w0 = desktop.conversation_clock_signature("work", "api", ts(1));
            let w1 = desktop.conversation_clock_signature("work", "api", ts(30));
            let limit = i64::try_from(AWAIT_LEAD_FOR.as_secs()).unwrap();
            let expired = desktop.conversation_clock_signature("work", "api", ts(limit));
            assert_eq!(w0, w1, "waiting does not repaint every second");
            assert_ne!(w0, expired, "waiting expiry triggers repaint");
        });

        // Running lead: changes every second to drive the live elapsed timer.
        cx.update(|cx| {
            view.update(cx, |this, _| {
                this.state.apply_lead_status(
                    "work",
                    "api",
                    Ok(lead_status("api", Some(ts(0)), None)),
                );
            });
            let desktop = view.read(cx);
            let r0 = desktop.conversation_clock_signature("work", "api", ts(5));
            let r1 = desktop.conversation_clock_signature("work", "api", ts(6));
            let quiet = i64::try_from(QUIET_AFTER.as_secs()).unwrap();
            let q0 = desktop.conversation_clock_signature("work", "api", ts(quiet - 1));
            let q1 = desktop.conversation_clock_signature("work", "api", ts(quiet));
            assert_ne!(r0, r1, "running elapsed ticks every second");
            assert_ne!(q0, q1, "quiet threshold triggers repaint");
        });

        let _ = cx.update_window(window.into(), |_, window, _| window.remove_window());
    }

    #[gpui_kit::test]
    fn lead_presence_renders_all_three_states_with_single_stop_and_auto_follows_bottom(
        cx: &mut TestAppContext,
    ) {
        let mut state = AppState::paired(["work"]);
        let now = SystemClock.now();
        // Enough messages to overflow the viewport so scroll auto-follow is exercised.
        for i in 1..=30i64 {
            state.sent(
                "work",
                "api",
                &format!("Message {i}: reviewing conversation layout and status updates."),
                EventId(i),
                Timestamp::from_millis(now.as_millis() - (40 - i) * 60_000),
            );
        }
        // Clear awaiting from the historical setup messages.
        state.apply_lead_status("work", "api", Ok(lead_status("api", None, None)));
        let screen = crate::Screen::Project {
            space: "work".into(),
            project: "api".into(),
            tab: crate::Tab::Conversation,
        };
        let (_dir, _rt, window, view) = test_desktop(cx, state, screen);
        let draw = |cx: &mut TestAppContext| {
            for _ in 0..4 {
                let _ = cx.update_window(window.into(), |_, window, cx| {
                    window.render_frame(cx);
                    window.simulate_next_frame(cx);
                });
                cx.run_until_parked();
            }
        };
        draw(cx);

        // Idle: no presence row and no Stop button anywhere.
        cx.update_window(window.into(), |_, window, _| {
            assert!(window.try_find("lead-presence-work-api").is_none());
            assert!(window.try_find("lead-presence-stop-work-api").is_none());
            assert!(window.try_find("stop-run").is_none());
        })
        .unwrap();

        // State 1: Waiting right after Send (auto-followed at bottom, no Stop yet).
        cx.update(|cx| {
            view.update(cx, |this, cx| {
                this.state.sent(
                    "work",
                    "api",
                    "Can you check open PRs?",
                    EventId(99),
                    SystemClock.now(),
                );
                cx.notify();
            });
        });
        draw(cx);
        cx.update_window(window.into(), |_, window, cx| {
            let row = window.find("lead-presence-work-api");
            let desktop = view.read(cx);
            assert!(
                row.visible(),
                "Waiting presence row should be visible: bounds={:?} viewport={:?} offset={:?} max_offset={:?} at_bottom={}",
                row.bounds(),
                window.viewport_size(),
                desktop.decision_scroll.offset(),
                desktop.decision_scroll.max_offset(),
                desktop.conversation_at_bottom,
            );
            assert!(window.try_find("lead-presence-stop-work-api").is_none());
            assert!(window.try_find("stop-run").is_none());
            let desktop = view.read(cx);
            assert_eq!(
                desktop.state.lead_presence("work", "api", &desktop.when()),
                Some(LeadPresence::Waiting)
            );
            assert!(
                desktop.conversation_at_bottom,
                "chat at bottom stays pinned when Waiting row appears"
            );
        })
        .unwrap();

        // State 2: Running with humanized step and inline Stop ghost button,
        // NO duplicate Stop in the header.
        let started = Timestamp::from_millis(SystemClock.now().as_millis() - 14_000);
        let step_at = Timestamp::from_millis(SystemClock.now().as_millis() - 3_000);
        cx.update(|cx| {
            view.update(cx, |this, cx| {
                this.state.apply_lead_status(
                    "work",
                    "api",
                    Ok(lead_status(
                        "api",
                        Some(started),
                        Some(("tool_use", "Called mcp__threadlane__list_tasks", step_at)),
                    )),
                );
                cx.notify();
            });
        });
        draw(cx);
        cx.update_window(window.into(), |_, window, cx| {
            let row = window.find("lead-presence-work-api");
            assert!(row.visible(), "Running presence row should be visible");
            let inline_stop = window.find("lead-presence-stop-work-api");
            assert!(
                inline_stop.visible(),
                "inline Stop button should be visible"
            );
            assert!(
                window.try_find("stop-run").is_none(),
                "Conversation header must not duplicate the Stop button"
            );
            let desktop = view.read(cx);
            assert!(matches!(
                desktop.state.lead_presence("work", "api", &desktop.when()),
                Some(LeadPresence::Running { ref step, stopping: false, .. })
                    if step == "Checking tasks"
            ));
        })
        .unwrap();

        // Switching to Tasks tab keeps Stop in the header (no presence row there).
        cx.update(|cx| {
            view.update(cx, |this, cx| {
                this.go(
                    crate::Screen::Project {
                        space: "work".into(),
                        project: "api".into(),
                        tab: crate::Tab::Tasks,
                    },
                    cx,
                );
                // Prevent the empty test ClientCore from overwriting state with a missing-hub error.
                this.project_load = None;
            });
        });
        draw(cx);
        cx.update_window(window.into(), |_, window, _| {
            assert!(window.try_find("lead-presence-work-api").is_none());
            assert!(
                window.try_find("stop-run").is_some(),
                "non-Conversation tabs keep Stop in the project header"
            );
        })
        .unwrap();

        // Return to Conversation and test State 3: Quiet (>= 10 min silent).
        let quiet_started = Timestamp::from_millis(SystemClock.now().as_millis() - 12 * 60_000);
        let quiet_step_at = Timestamp::from_millis(SystemClock.now().as_millis() - 10 * 60_000);
        cx.update(|cx| {
            view.update(cx, |this, cx| {
                this.state.apply_lead_status(
                    "work",
                    "api",
                    Ok(lead_status(
                        "api",
                        Some(quiet_started),
                        Some((
                            "tool_use",
                            "Called mcp__threadlane__github_cli",
                            quiet_step_at,
                        )),
                    )),
                );
                this.go(
                    crate::Screen::Project {
                        space: "work".into(),
                        project: "api".into(),
                        tab: crate::Tab::Conversation,
                    },
                    cx,
                );
                this.project_load = None;
            });
        });
        draw(cx);
        cx.update_window(window.into(), |_, window, cx| {
            let row = window.find("lead-presence-work-api");
            assert!(row.visible(), "Quiet presence row should be visible");
            assert!(window.find("lead-presence-stop-work-api").visible());
            assert!(window.try_find("stop-run").is_none());
            let desktop = view.read(cx);
            assert!(matches!(
                desktop.state.lead_presence("work", "api", &desktop.when()),
                Some(LeadPresence::Quiet { ref label, .. }) if label == "Quiet for 10 min"
            ));
        })
        .unwrap();

        // Clicking the inline Stop ghost button requests a stop via pointer dispatch.
        cx.update_window(window.into(), |_, window, cx| {
            window.click("lead-presence-stop-work-api", cx);
        })
        .unwrap();
        cx.update(|cx| {
            let desktop = view.read(cx);
            let target = threadlane_core::client::LaneTarget::Lead {
                project: Some("api".to_owned()),
            };
            assert!(
                desktop.state.stopping("work", &target),
                "clicking inline Stop must start a stop request for the lead"
            );
        });
        draw(cx);

        // Scroll up so the user is reading older history, then update step:
        // must not hijack scroll back to bottom.
        let _ = cx.update_window(window.into(), |_, window, cx| {
            window.dispatch_event(
                gpui_kit::PlatformInput::ScrollWheel(ScrollWheelEvent {
                    position: point(px(500.), px(400.)),
                    delta: ScrollDelta::Pixels(point(px(0.), px(400.))),
                    modifiers: Default::default(),
                    touch_phase: TouchPhase::Started,
                }),
                cx,
            );
        });
        draw(cx);
        let scrolled_y = cx.update(|cx| view.read(cx).decision_scroll.offset().y);
        assert!(
            scrolled_y > -view.read_with(cx, |d, _| d.decision_scroll.max_offset().y),
            "should have scrolled away from bottom"
        );
        cx.update(|cx| {
            view.update(cx, |this, cx| {
                this.state.apply_lead_status(
                    "work",
                    "api",
                    Ok(lead_status(
                        "api",
                        Some(quiet_started),
                        Some((
                            "tool_use",
                            "Called mcp__threadlane__send_message",
                            SystemClock.now(),
                        )),
                    )),
                );
                cx.notify();
            });
        });
        draw(cx);
        let after_update_y = cx.update(|cx| view.read(cx).decision_scroll.offset().y);
        assert_eq!(
            after_update_y, scrolled_y,
            "presence update must not jump scroll when user scrolled up"
        );

        // Run ends: presence row disappears.
        cx.update(|cx| {
            view.update(cx, |this, cx| {
                this.state
                    .apply_lead_status("work", "api", Ok(lead_status("api", None, None)));
                cx.notify();
            });
        });
        draw(cx);
        cx.update_window(window.into(), |_, window, _| {
            assert!(
                window.try_find("lead-presence-work-api").is_none(),
                "presence row must disappear when the run ends"
            );
            assert!(window.try_find("lead-presence-stop-work-api").is_none());
            assert!(window.try_find("stop-run").is_none());
        })
        .unwrap();

        let _ = cx.update_window(window.into(), |_, window, _| window.remove_window());
    }

    #[gpui_kit::test]
    fn main_space_chat_shows_inline_presence_without_duplicate_header_stop(
        cx: &mut TestAppContext,
    ) {
        use threadlane_core::client::ProjectSummary;
        use threadlane_core::ids::ProjectId;
        use threadlane_core::model::Mode;

        let mut state = AppState::paired(["work"]);
        let now = SystemClock.now();
        let general = ProjectSummary {
            id: ProjectId(1),
            name: "General".to_owned(),
            is_general: true,
            paused: false,
            mode_ceiling: Some(Mode::Autonomous),
            archived: false,
            reference_links: Vec::new(),
        };
        state.project_created("work", general);
        state.apply_lead_status(
            "work",
            "General",
            Ok(lead_status(
                "General",
                Some(Timestamp::from_millis(now.as_millis() - 18_000)),
                Some((
                    "tool_use",
                    "Called mcp__threadlane__list_tasks",
                    Timestamp::from_millis(now.as_millis() - 2_000),
                )),
            )),
        );
        let screen = crate::Screen::Project {
            space: "work".into(),
            project: "General".into(),
            tab: crate::Tab::Conversation,
        };
        let (_dir, _rt, window, view) = test_desktop(cx, state, screen);
        for _ in 0..3 {
            let _ = cx.update_window(window.into(), |_, window, cx| {
                window.render_frame(cx);
                window.simulate_next_frame(cx);
            });
            cx.run_until_parked();
        }
        cx.update_window(window.into(), |_, window, cx| {
            assert!(
                view.read(cx).is_main_chat("work", "General"),
                "General should take the main Space Chat header branch"
            );
            assert!(window.find("lead-presence-work-General").visible());
            assert!(window.find("lead-presence-stop-work-General").visible());
            assert!(
                window.try_find("stop-run").is_none(),
                "Main Space Chat header must not render a duplicate Stop button"
            );
        })
        .unwrap();
        let _ = cx.update_window(window.into(), |_, window, _| window.remove_window());
    }

    fn lead_feed_item(
        space: &str,
        project: &str,
        seq: i64,
        text: &str,
        at: Timestamp,
    ) -> threadlane_client::SpaceFeedItem {
        use threadlane_core::client::FeedItem;
        use threadlane_core::ids::{OutboxId, ProjectId};
        use threadlane_core::model::{OutboxKind, OutboxMessage, OutboxStatus, Urgency};

        threadlane_client::SpaceFeedItem {
            space: space.to_owned(),
            item: FeedItem {
                seq,
                delivered_at: at,
                project_name: Some(project.to_owned()),
                digest: Vec::new(),
                message: OutboxMessage {
                    trace_id: None,
                    id: OutboxId(seq),
                    project_id: Some(ProjectId(2)),
                    lane_id: None,
                    session_id: None,
                    run_id: None,
                    tool_call_id: None,
                    kind: OutboxKind::Message,
                    decision_id: None,
                    channel: "client".to_owned(),
                    body: serde_json::json!({ "text": text }),
                    urgency: Urgency::Normal,
                    status: OutboxStatus::Sent,
                    not_before: None,
                    attempts: 1,
                    channel_message_id: None,
                    created_at: at,
                    sent_at: Some(at),
                    delivery_seq: Some(seq),
                },
            },
        }
    }

    #[gpui_kit::test]
    fn composer_ime_candidate_keys_preserve_lead_drafts(cx: &mut TestAppContext) {
        assert_composer_ime(cx, false);
    }

    #[gpui_kit::test]
    fn composer_ime_candidate_keys_preserve_task_drafts(cx: &mut TestAppContext) {
        assert_composer_ime(cx, true);
    }

    fn assert_composer_ime(cx: &mut TestAppContext, task: bool) {
        use gpui_kit::{Bounds, ElementInputHandler, Focusable as _, InputHandler as _};
        use threadlane_core::client::ProjectSummary;
        use threadlane_core::ids::{ProjectId, TaskId};
        use threadlane_desktop::{Destination, ReplyQuote, TaskLoad};

        let mut state = AppState::paired(["work"]);
        // The test client has no hub. Never advance the send hold or send real messages.
        state.set_hold_messages(true).unwrap();
        state.project_created(
            "work",
            ProjectSummary {
                id: ProjectId(1),
                name: "General".into(),
                is_general: true,
                paused: false,
                mode_ceiling: None,
                archived: false,
                reference_links: Vec::new(),
            },
        );
        let (screen, dest) = if task {
            let id = TaskId(42);
            state.apply_task(TaskLoad::loaded(
                "work".into(),
                super::super::task::composer_test_task(false),
                Vec::new(),
            ));
            (
                crate::Screen::Task {
                    space: "work".into(),
                    task: id,
                },
                Destination::Task("work".into(), id),
            )
        } else {
            (
                crate::Screen::Project {
                    space: "work".into(),
                    project: "General".into(),
                    tab: crate::Tab::Conversation,
                },
                Destination::Lead("work".into(), "General".into()),
            )
        };
        state.reply_to_message(&dest, ReplyQuote::new("Lead", "", "Quoted text"));
        let (_dir, _rt, window, view) = test_desktop(cx, state, screen);
        let compose = cx.update(|cx| {
            let desktop = view.read(cx);
            if task {
                desktop.task_composer.clone()
            } else {
                desktop.composer.clone()
            }
        });
        let mut ime = ElementInputHandler::new(Bounds::default(), compose.clone());
        let draw = |cx: &mut TestAppContext| {
            for _ in 0..3 {
                cx.update_window(window.into(), |_, window, cx| window.render_frame(cx))
                    .unwrap();
                cx.run_until_parked();
            }
        };
        draw(cx);
        cx.update_window(window.into(), |_, window, cx| {
            compose.focus_handle(cx).focus(window, cx);
            window.render_frame(cx);
            window.input("draft #", cx);
        })
        .unwrap();
        draw(cx);
        // Simulate the platform marking preedit. The following window key
        // events deliberately bypass native IME translation.
        cx.update_window(window.into(), |_, window, cx| {
            ime.replace_and_mark_text_in_range(None, "ni", Some(2..2), window, cx);
        })
        .unwrap();
        draw(cx);
        for key in ["enter", "escape"] {
            cx.update_window(window.into(), |_, window, cx| {
                assert!(ime.marked_text_range(window, cx).is_some());
                assert!(window.find("mention-popover").visible());
                window.press(key, cx);
            })
            .unwrap();
            draw(cx);
            cx.update_window(window.into(), |_, window, cx| {
                let desktop = view.read(cx);
                assert_eq!(
                    compose.read(cx).value().as_str(),
                    "draft #ni",
                    "{task} {key}"
                );
                assert_eq!(desktop.state.held_seconds(&dest), None, "{task} {key}");
                assert!(!desktop.state.is_sending(&dest), "{task} {key}");
                assert!(desktop.state.draft_reply(&dest).is_some(), "{task} {key}");
                assert!(window.find("mention-popover").visible(), "{task} {key}");
            })
            .unwrap();
        }
        cx.update_window(window.into(), |_, window, cx| {
            ime.replace_and_mark_text_in_range(None, "", None, window, cx);
            assert!(ime.marked_text_range(window, cx).is_none());
            window.press("escape", cx);
        })
        .unwrap();
        draw(cx);
        cx.update_window(window.into(), |_, window, cx| {
            assert!(window.try_find("mention-popover").is_none());
            assert!(view.read(cx).state.draft_reply(&dest).is_some());
            // Separate the new preedit from the picker token.
            window.input(" new ", cx);
            ime.replace_and_mark_text_in_range(None, "ni", Some(2..2), window, cx);
        })
        .unwrap();
        draw(cx);
        cx.update_window(window.into(), |_, window, cx| {
            assert!(window.try_find("mention-popover").is_none());
            window.press("enter", cx);
            window.press("escape", cx);
        })
        .unwrap();
        draw(cx);
        cx.update_window(window.into(), |_, window, cx| {
            assert!(view.read(cx).state.draft_reply(&dest).is_some());
            assert_eq!(view.read(cx).state.held_seconds(&dest), None);
            assert!(!view.read(cx).state.is_sending(&dest));
            ime.replace_and_mark_text_in_range(None, "", None, window, cx);
            window.press("escape", cx);
            ime.replace_and_mark_text_in_range(None, "ni", None, window, cx);
            ime.replace_text_in_range(None, "日", window, cx);
            assert!(ime.marked_text_range(window, cx).is_none());
        })
        .unwrap();
        draw(cx);
        cx.update_window(window.into(), |_, window, cx| {
            assert!(view.read(cx).state.draft_reply(&dest).is_none());
            window.press("shift-enter", cx);
        })
        .unwrap();
        draw(cx);
        cx.update_window(window.into(), |_, window, cx| {
            assert!(compose.read(cx).value().ends_with('\n'));
            assert_eq!(view.read(cx).state.held_seconds(&dest), None);
            window.press("enter", cx);
        })
        .unwrap();
        draw(cx);
        cx.update_window(window.into(), |_, window, cx| {
            assert_eq!(
                view.read(cx).state.held_seconds(&dest),
                Some(threadlane_desktop::SEND_HOLD_SECONDS)
            );
            window.remove_window();
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn project_conversation_reply_chip_context_menu_keyboard_and_escape_flow(
        cx: &mut TestAppContext,
    ) {
        use gpui_kit::{
            Focusable as _, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, PlatformInput,
        };
        use threadlane_core::client::ProjectSummary;
        use threadlane_core::ids::ProjectId;
        use threadlane_core::model::Mode;
        use threadlane_desktop::Destination;

        let mut state = AppState::paired(["work"]);
        let now = SystemClock.now();
        let general = ProjectSummary {
            id: ProjectId(1),
            name: "General".to_owned(),
            is_general: true,
            paused: false,
            mode_ceiling: Some(Mode::Autonomous),
            archived: false,
            reference_links: Vec::new(),
        };
        let api = ProjectSummary {
            id: ProjectId(2),
            name: "api".to_owned(),
            is_general: false,
            paused: false,
            mode_ceiling: Some(Mode::Autonomous),
            archived: false,
            reference_links: Vec::new(),
        };
        state.project_created("work", general);
        state.project_created("work", api);
        state.receive(lead_feed_item(
            "work",
            "api",
            1,
            "Ready to merge PR #800?",
            Timestamp::from_millis(now.as_millis() - 120_000),
        ));
        state.sent(
            "work",
            "api",
            "Checking the build first.",
            EventId(10),
            Timestamp::from_millis(now.as_millis() - 60_000),
        );
        state.apply_lead_status("work", "api", Ok(lead_status("api", None, None)));

        let screen = crate::Screen::Project {
            space: "work".into(),
            project: "api".into(),
            tab: crate::Tab::Conversation,
        };
        let (_dir, _rt, window, view) = test_desktop(cx, state, screen);
        let draw = |cx: &mut TestAppContext| {
            for _ in 0..4 {
                let _ = cx.update_window(window.into(), |_, window, cx| {
                    window.render_frame(cx);
                    window.simulate_next_frame(cx);
                });
                cx.run_until_parked();
            }
        };
        draw(cx);

        let dest = Destination::Lead("work".into(), "api".into());

        // Non-General project conversation exposes Reply on both Lead and owner messages.
        cx.update_window(window.into(), |_, window, cx| {
            assert!(
                !view.read(cx).is_main_chat("work", "api"),
                "test targets a regular project conversation, not General"
            );
            assert!(window.try_find("composer-reply-chip").is_none());
            assert!(window.find("reply-conversation-work-api-lead-1").visible());
            assert!(window.find("reply-conversation-work-api-you-10").visible());
        })
        .unwrap();

        // Right-clicking the Lead message opens the context menu with "Copy text" and "Reply".
        cx.update_window(window.into(), |_, window, cx| {
            let center = window
                .find("menu-conversation-work-api-lead-1")
                .bounds()
                .center();
            window.dispatch_event(
                PlatformInput::MouseDown(MouseDownEvent {
                    button: MouseButton::Right,
                    position: center,
                    modifiers: Modifiers::default(),
                    click_count: 1,
                    first_mouse: false,
                }),
                cx,
            );
            window.dispatch_event(
                PlatformInput::MouseUp(MouseUpEvent {
                    button: MouseButton::Right,
                    position: center,
                    modifiers: Modifiers::default(),
                    click_count: 1,
                }),
                cx,
            );
        })
        .unwrap();
        draw(cx);

        // Navigate via keyboard in the open context menu to "Reply" (second item) and activate it.
        cx.update_window(window.into(), |_, window, cx| {
            window.press("down", cx);
            window.press("down", cx);
            window.press("enter", cx);
        })
        .unwrap();
        draw(cx);

        cx.update_window(window.into(), |_, window, cx| {
            assert!(
                window.find("composer-reply-chip").visible(),
                "choosing Reply from context menu must show the composer reply chip"
            );
            assert!(window.find("composer-reply-cancel").visible());
            let desktop = view.read(cx);
            let reply = desktop
                .state
                .draft_reply(&dest)
                .expect("reply quote attached");
            assert_eq!(reply.author, "Lead");
            assert_eq!(reply.text, "Ready to merge PR #800?");
            assert!(!reply.time.is_empty());
            assert!(
                desktop.composer.focus_handle(cx).is_focused(window),
                "composer textarea must hold keyboard focus after choosing Reply"
            );
        })
        .unwrap();

        // Type draft text, then click the Reply button on the owner's own message:
        // the chip switches to "You" without losing typed draft text.
        cx.update_window(window.into(), |_, window, cx| {
            window.input("Looks good", cx);
        })
        .unwrap();
        draw(cx);
        cx.update_window(window.into(), |_, window, cx| {
            window.click("reply-conversation-work-api-you-10", cx);
        })
        .unwrap();
        draw(cx);
        cx.update_window(window.into(), |_, window, cx| {
            assert!(window.find("composer-reply-chip").visible());
            let desktop = view.read(cx);
            let reply = desktop
                .state
                .draft_reply(&dest)
                .expect("owner reply quote attached");
            assert_eq!(reply.author, "You");
            assert_eq!(reply.text, "Checking the build first.");
            assert_eq!(desktop.state.draft(&dest), "Looks good");
        })
        .unwrap();

        // Clicking the chip's close button dismisses it and keeps draft text + composer focus.
        cx.update_window(window.into(), |_, window, cx| {
            window.click("composer-reply-cancel", cx);
        })
        .unwrap();
        draw(cx);
        cx.update_window(window.into(), |_, window, cx| {
            assert!(window.try_find("composer-reply-chip").is_none());
            let desktop = view.read(cx);
            assert_eq!(desktop.state.draft_reply(&dest), None);
            assert_eq!(desktop.state.draft(&dest), "Looks good");
            assert!(desktop.composer.focus_handle(cx).is_focused(window));
        })
        .unwrap();

        // Re-reply to Lead, open the @ mention popover, and verify Escape layering:
        // first Escape closes the mention popover; second Escape cancels the reply chip
        // while keeping focus in the composer.
        cx.update_window(window.into(), |_, window, cx| {
            window.click("reply-conversation-work-api-lead-1", cx);
        })
        .unwrap();
        draw(cx);
        cx.update_window(window.into(), |_, window, cx| {
            window.input(" @", cx);
        })
        .unwrap();
        draw(cx);
        cx.update_window(window.into(), |_, window, _| {
            assert!(window.find("mention-popover").visible());
            assert!(window.find("composer-reply-chip").visible());
        })
        .unwrap();

        cx.update_window(window.into(), |_, window, cx| {
            window.press("escape", cx);
        })
        .unwrap();
        draw(cx);
        cx.update_window(window.into(), |_, window, cx| {
            assert!(
                window.try_find("mention-popover").is_none(),
                "first Escape must close the mention popover"
            );
            assert!(
                window.find("composer-reply-chip").visible(),
                "closing mention popover must keep the reply chip"
            );
            assert!(view.read(cx).composer.focus_handle(cx).is_focused(window));
        })
        .unwrap();

        cx.update_window(window.into(), |_, window, cx| {
            window.press("escape", cx);
        })
        .unwrap();
        draw(cx);
        cx.update_window(window.into(), |_, window, cx| {
            assert!(
                window.try_find("composer-reply-chip").is_none(),
                "second Escape must cancel the reply chip"
            );
            assert_eq!(view.read(cx).state.draft_reply(&dest), None);
            assert!(
                view.read(cx).composer.focus_handle(cx).is_focused(window),
                "cancelling reply via Escape keeps focus in the composer"
            );
        })
        .unwrap();

        // Re-reply to Lead, open the New task form (focusing task_goal), and verify
        // Escape (#1 blurs task_goal, #2 closes New task form) keeps the chat reply
        // chip intact, while Escape #3 (outside inputs with no form open) clears it.
        cx.update_window(window.into(), |_, window, cx| {
            window.click("reply-conversation-work-api-lead-1", cx);
        })
        .unwrap();
        draw(cx);
        cx.update_window(window.into(), |_, window, cx| {
            view.update(cx, |this, cx| {
                this.show_new_task_form("work", "api", window, cx);
            });
        })
        .unwrap();
        draw(cx);
        cx.update_window(window.into(), |_, window, cx| {
            let desktop = view.read(cx);
            assert!(desktop.state.task_form("work", "api").is_some());
            assert!(
                desktop.task_goal.focus_handle(cx).is_focused(window),
                "opening New task form must focus its prompt field"
            );
            view.update(cx, |this, cx| this.dismiss_keyboard_focus(window, cx));
        })
        .unwrap();
        draw(cx);
        cx.update_window(window.into(), |_, window, cx| {
            let desktop = view.read(cx);
            assert!(
                !desktop.task_goal.focus_handle(cx).is_focused(window),
                "first Escape must blur the New task prompt field"
            );
            assert!(desktop.state.task_form("work", "api").is_some());
            assert!(
                desktop.state.draft_reply(&dest).is_some(),
                "pressing Escape inside the New task form must not clear the chat reply chip"
            );
            view.update(cx, |this, cx| this.dismiss_keyboard_focus(window, cx));
        })
        .unwrap();
        draw(cx);
        cx.update_window(window.into(), |_, window, cx| {
            let desktop = view.read(cx);
            assert!(
                desktop.state.task_form("work", "api").is_none(),
                "second Escape must close the New task form"
            );
            assert!(
                window.find("composer-reply-chip").visible(),
                "closing the New task form via Escape must keep the chat reply chip"
            );
            assert!(desktop.state.draft_reply(&dest).is_some());
            view.update(cx, |this, cx| this.dismiss_keyboard_focus(window, cx));
        })
        .unwrap();
        draw(cx);
        cx.update_window(window.into(), |_, window, cx| {
            assert!(
                window.try_find("composer-reply-chip").is_none(),
                "third Escape (no other input or form open) clears the visible reply chip"
            );
            assert_eq!(view.read(cx).state.draft_reply(&dest), None);
        })
        .unwrap();

        // Re-reply to Lead and submit: the outgoing message carries the prefixed quote block.
        cx.update_window(window.into(), |_, window, cx| {
            window.click("reply-conversation-work-api-lead-1", cx);
        })
        .unwrap();
        draw(cx);
        cx.update_window(window.into(), |_, window, cx| {
            view.update(cx, |this, cx| {
                this.submit_draft(window, cx);
            });
        })
        .unwrap();
        draw(cx);
        cx.update(|cx| {
            let desktop = view.read(cx);
            let sent = desktop
                .state
                .outgoing()
                .find(|outgoing| outgoing.destination == dest)
                .expect("outgoing reply queued");
            assert!(
                sent.text.starts_with("> **Lead** · ")
                    && sent
                        .text
                        .contains("\n> Ready to merge PR #800?\n\nLooks good @"),
                "sent message must carry the quoted block and typed body: {:?}",
                sent.text
            );
        });

        let _ = cx.update_window(window.into(), |_, window, _| window.remove_window());
    }

    #[gpui_kit::test]
    fn reference_links_show_under_the_header_and_are_edited_in_setup(cx: &mut TestAppContext) {
        use threadlane_core::client::ProjectSummary;
        use threadlane_core::ids::ProjectId;
        use threadlane_core::reference::ReferenceLink;

        let project = |id, name: &str, archived, reference_links| ProjectSummary {
            id: ProjectId(id),
            name: name.to_owned(),
            is_general: name == "General",
            paused: false,
            mode_ceiling: None,
            archived,
            reference_links,
        };
        let runbook = ReferenceLink {
            name: "Runbook".to_owned(),
            url: "https://wiki.example.com/runbook".to_owned(),
        };
        let mut state = AppState::paired(["work"]);
        state.project_created("work", project(3, "site", false, vec![runbook.clone()]));
        state.project_created("work", project(2, "General", false, vec![runbook.clone()]));
        state.project_created("work", project(4, "other", false, Vec::new()));
        state.project_created("work", project(5, "old", true, vec![runbook.clone()]));
        let screen = |project: &str, tab| crate::Screen::Project {
            space: "work".into(),
            project: project.into(),
            tab,
        };
        let (_dir, _rt, window, view) = test_desktop(cx, state, screen("site", crate::Tab::Tasks));
        let mut found = |screen, ids: [&'static str; 4]| {
            view.update(cx, |this, cx| this.go(screen, cx));
            for _ in 0..3 {
                let _ = cx.update_window(window.into(), |_, window, cx| {
                    window.render_frame(cx);
                    window.simulate_next_frame(cx);
                });
                cx.run_until_parked();
            }
            cx.update_window(window.into(), |_, window, _| {
                ids.map(|id| window.try_find(id).is_some())
            })
            .unwrap()
        };
        let ids = [
            "reference-0",
            "setup-reference-0",
            "add-reference",
            "reference-save",
        ];
        assert_eq!(
            found(screen("site", crate::Tab::Tasks), ids),
            [true, false, false, false]
        );
        assert_eq!(
            found(screen("site", crate::Tab::Setup), ids),
            [false, true, true, false]
        );
        assert_eq!(
            found(screen("other", crate::Tab::Tasks), ids),
            [false, false, false, false]
        );
        // General's conversation is the space's Chat page, with its own header.
        assert_eq!(
            found(screen("General", crate::Tab::Conversation), ids),
            [true, false, false, false]
        );
        // An archived project lists its links and offers no new one.
        assert_eq!(
            found(screen("old", crate::Tab::Setup), ids),
            [false, true, false, false]
        );

        // Edit opens the form with the link in it; a bad address stays there.
        let form = crate::screens::references::ReferenceForm {
            space: "work".into(),
            project: "site".into(),
            original: Some(runbook.clone()),
        };
        cx.update_window(window.into(), |_, window, cx| {
            view.update(cx, |this, cx| {
                this.open_reference_form(form.clone(), window, cx);
                assert_eq!(this.reference_name.read(cx).value(), "Runbook");
                assert_eq!(this.reference_url.read(cx).value(), runbook.url.as_str());
                this.reference_url.update(cx, |input, cx| {
                    input.set_value("http://wiki.example.com", window, cx);
                });
                this.submit_reference(cx);
                assert_eq!(this.reference_form.as_ref(), Some(&form));
                assert!(!this.reference_saving, "nothing was sent");
                assert_eq!(this.state.reference_links("work", "site"), [runbook]);
            });
        })
        .unwrap();
        let _ = cx.update_window(window.into(), |_, window, _| window.remove_window());
    }

    #[gpui_kit::test]
    fn archived_project_conversation_hides_reply_controls(cx: &mut TestAppContext) {
        use threadlane_core::client::ProjectSummary;
        use threadlane_core::ids::ProjectId;
        use threadlane_core::model::Mode;

        let mut state = AppState::paired(["work"]);
        let now = SystemClock.now();
        state.project_created(
            "work",
            ProjectSummary {
                id: ProjectId(3),
                name: "old".to_owned(),
                is_general: false,
                paused: false,
                mode_ceiling: Some(Mode::Autonomous),
                archived: true,
                reference_links: Vec::new(),
            },
        );
        state.receive(lead_feed_item(
            "work",
            "old",
            1,
            "Archived lead message.",
            Timestamp::from_millis(now.as_millis() - 120_000),
        ));
        state.sent(
            "work",
            "old",
            "Archived owner message.",
            EventId(20),
            Timestamp::from_millis(now.as_millis() - 60_000),
        );
        let screen = crate::Screen::Project {
            space: "work".into(),
            project: "old".into(),
            tab: crate::Tab::Conversation,
        };
        let (_dir, _rt, window, _view) = test_desktop(cx, state, screen);
        for _ in 0..3 {
            let _ = cx.update_window(window.into(), |_, window, cx| {
                window.render_frame(cx);
                window.simulate_next_frame(cx);
            });
            cx.run_until_parked();
        }
        cx.update_window(window.into(), |_, window, _| {
            assert!(
                window
                    .try_find("reply-conversation-work-old-lead-1")
                    .is_none()
            );
            assert!(
                window
                    .try_find("reply-conversation-work-old-you-20")
                    .is_none()
            );
            assert!(window.try_find("composer-reply-chip").is_none());
        })
        .unwrap();
        let _ = cx.update_window(window.into(), |_, window, _| window.remove_window());
    }

    #[gpui_kit::test]
    fn reply_binds_to_source_conversation_and_retargeting_never_forwards_quote(
        cx: &mut TestAppContext,
    ) {
        use threadlane_core::client::ProjectSummary;
        use threadlane_core::ids::ProjectId;
        use threadlane_core::model::Mode;
        use threadlane_desktop::Destination;

        let mut state = AppState::paired(["work", "home"]);
        let now = SystemClock.now();
        for (space, id, name, is_general) in [
            ("work", 1, "General", true),
            ("work", 2, "api", false),
            ("work", 3, "web", false),
            ("home", 1, "General", true),
        ] {
            state.project_created(
                space,
                ProjectSummary {
                    id: ProjectId(id),
                    name: name.to_owned(),
                    is_general,
                    paused: false,
                    mode_ceiling: Some(Mode::Autonomous),
                    archived: false,
                    reference_links: Vec::new(),
                },
            );
        }
        state.receive(lead_feed_item(
            "work",
            "api",
            1,
            "Confidential api roadmap update.",
            Timestamp::from_millis(now.as_millis() - 120_000),
        ));
        state.apply_lead_status("work", "api", Ok(lead_status("api", None, None)));

        let screen = crate::Screen::Project {
            space: "work".into(),
            project: "api".into(),
            tab: crate::Tab::Conversation,
        };
        let (_dir, _rt, window, view) = test_desktop(cx, state, screen);
        let draw = |cx: &mut TestAppContext| {
            for _ in 0..4 {
                let _ = cx.update_window(window.into(), |_, window, cx| {
                    window.render_frame(cx);
                    window.simulate_next_frame(cx);
                });
                cx.run_until_parked();
            }
        };
        draw(cx);

        let api = Destination::Lead("work".into(), "api".into());
        let web = Destination::Lead("work".into(), "web".into());
        let home_general = Destination::Lead("home".into(), "General".into());

        // Order 1: On project A (work/api), select another space's project (home/General)
        // in the To: dropdown menu, type a draft for it, then choose Reply on A's Lead
        // message. Reply must bind back to A, keep home/General's draft untouched, and
        // deliver A's quote + reply text to A (never to home/General).
        cx.update_window(window.into(), |_, window, cx| {
            assert_eq!(
                view.read(cx).state.lead_targets(),
                [
                    ("work", "General"),
                    ("work", "api"),
                    ("work", "web"),
                    ("home", "General"),
                ]
            );
            window.click("target", cx);
        })
        .unwrap();
        draw(cx);
        cx.update_window(window.into(), |_, window, cx| {
            assert!(
                window.find("popup-menu").visible(),
                "clicking To: must open the recipient dropdown menu"
            );
            window.within("popup-menu").click(3usize, cx);
        })
        .unwrap();
        draw(cx);
        cx.update_window(window.into(), |_, window, cx| {
            assert_eq!(
                view.read(cx).state.chat_target("work", "api"),
                ("home", "General"),
                "To: picker must switch recipient to home/General"
            );
            view.update(cx, |this, cx| {
                this.state.edit_draft(&home_general, "Keep for home");
                this.sync_drafts(window, cx);
                cx.notify();
            });
        })
        .unwrap();
        draw(cx);

        cx.update_window(window.into(), |_, window, cx| {
            window.click("reply-conversation-work-api-lead-1", cx);
        })
        .unwrap();
        draw(cx);

        cx.update_window(window.into(), |_, window, cx| {
            assert!(window.find("composer-reply-chip").visible());
            let desktop = view.read(cx);
            assert_eq!(
                desktop.state.chat_target("work", "api"),
                ("work", "api"),
                "choosing Reply on A must bind To: back to A"
            );
            assert_eq!(
                desktop
                    .state
                    .draft_reply(&api)
                    .map(|reply| reply.text.as_str()),
                Some("Confidential api roadmap update.")
            );
            assert_eq!(desktop.state.draft_reply(&home_general), None);
            assert_eq!(desktop.state.draft(&home_general), "Keep for home");
            assert_eq!(desktop.state.draft(&api), "");
        })
        .unwrap();

        cx.update_window(window.into(), |_, window, cx| {
            window.input("Reply bound to api", cx);
        })
        .unwrap();
        draw(cx);
        cx.update_window(window.into(), |_, window, cx| {
            view.update(cx, |this, cx| {
                this.submit_draft(window, cx);
            });
        })
        .unwrap();
        draw(cx);
        cx.update(|cx| {
            let desktop = view.read(cx);
            let outgoing: Vec<_> = desktop.state.outgoing().collect();
            assert_eq!(outgoing.len(), 1);
            assert_eq!(outgoing[0].destination, api);
            assert!(
                outgoing[0]
                    .text
                    .contains("Confidential api roadmap update.")
                    && outgoing[0].text.ends_with("\n\nReply bound to api"),
                "api must receive the quoted reply: {:?}",
                outgoing[0].text
            );
            assert!(
                desktop
                    .state
                    .outgoing()
                    .all(|send| send.destination != home_general),
                "other paired space must not receive A's reply"
            );
        });

        // Cancel the held send on api so Order 2 starts cleanly on A.
        cx.update_window(window.into(), |_, window, cx| {
            view.update(cx, |this, cx| {
                assert!(this.undo_draft(window, cx));
                this.state.edit_draft(&api, "");
                this.state.clear_reply(&api);
                this.sync_drafts(window, cx);
                cx.notify();
            });
        })
        .unwrap();
        draw(cx);

        // Order 2: On project A (work/api), attach Reply to A's Lead message, type text,
        // then pick project B (work/web) from the To: dropdown menu.
        // Changing To: must drop A's reply chip instead of forwarding A's quote to B.
        cx.update_window(window.into(), |_, window, cx| {
            window.click("reply-conversation-work-api-lead-1", cx);
        })
        .unwrap();
        draw(cx);
        cx.update_window(window.into(), |_, window, cx| {
            window.input("Unrelated note for web", cx);
        })
        .unwrap();
        draw(cx);
        cx.update_window(window.into(), |_, window, cx| {
            assert!(window.find("composer-reply-chip").visible());
            assert_eq!(view.read(cx).state.draft(&api), "Unrelated note for web");
        })
        .unwrap();

        // Open the To: picker and click `work · web` (index 2 in lead_targets).
        cx.update_window(window.into(), |_, window, cx| {
            window.click("target", cx);
        })
        .unwrap();
        draw(cx);
        cx.update_window(window.into(), |_, window, cx| {
            assert!(
                window.find("popup-menu").visible(),
                "clicking To: must open the recipient dropdown menu"
            );
            window.within("popup-menu").click(2usize, cx);
        })
        .unwrap();
        draw(cx);

        cx.update_window(window.into(), |_, window, cx| {
            let desktop = view.read(cx);
            assert_eq!(
                desktop.state.chat_target("work", "api"),
                ("work", "web"),
                "To: picker must switch recipient to web"
            );
            assert!(
                window.try_find("composer-reply-chip").is_none(),
                "switching To: away from A must clear the reply chip instead of forwarding it"
            );
            assert_eq!(desktop.state.draft_reply(&api), None);
            assert_eq!(desktop.state.draft_reply(&web), None);
            assert_eq!(desktop.state.draft(&web), "Unrelated note for web");
        })
        .unwrap();

        cx.update_window(window.into(), |_, window, cx| {
            view.update(cx, |this, cx| {
                this.submit_draft(window, cx);
            });
        })
        .unwrap();
        draw(cx);
        cx.update(|cx| {
            let desktop = view.read(cx);
            let outgoing: Vec<_> = desktop.state.outgoing().collect();
            assert_eq!(outgoing.len(), 1);
            assert_eq!(outgoing[0].destination, web);
            assert_eq!(
                outgoing[0].text, "Unrelated note for web",
                "web must receive only the typed body with no quoted message from api"
            );
            assert!(
                !outgoing[0]
                    .text
                    .contains("Confidential api roadmap update."),
                "api's quote must never leak to web"
            );
        });

        // Order 1b: While To: points at home/General with an active Send Hold,
        // clicking Reply on api must keep home/General's Undo hold accessible
        // instead of switching recipient or attaching api's quote to home/General.
        cx.update_window(window.into(), |_, window, cx| {
            view.update(cx, |this, cx| {
                assert!(this.undo_draft(window, cx));
                this.state
                    .set_chat_target(("work", "api"), ("home", "General"));
                this.sync_drafts(window, cx);
                this.submit_draft(window, cx);
            });
        })
        .unwrap();
        draw(cx);
        cx.update_window(window.into(), |_, window, cx| {
            assert!(window.find("undo-send").visible());
            window.click("reply-conversation-work-api-lead-1", cx);
        })
        .unwrap();
        draw(cx);
        cx.update_window(window.into(), |_, window, cx| {
            let desktop = view.read(cx);
            assert_eq!(
                desktop.state.chat_target("work", "api"),
                ("home", "General"),
                "clicking Reply on api during an active hold to home/General must not hide Undo"
            );
            assert!(window.find("undo-send").visible());
            assert_eq!(desktop.state.draft_reply(&home_general), None);
            assert!(window.try_find("composer-reply-chip").is_none());
        })
        .unwrap();

        let _ = cx.update_window(window.into(), |_, window, _| window.remove_window());
    }
}

/// A board card on its way to another column.
#[derive(Clone)]
pub(crate) struct BoardDrag {
    space: String,
    id: TaskId,
    title: String,
    from: &'static str,
}

impl Render for BoardDrag {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .max_w(BOARD_COLUMN_MIN)
            .p(SM)
            .rounded(ROW_RADIUS)
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().background)
            .shadow_md()
            .text_size(TYPE_BODY)
            .truncate()
            .child(self.title.clone())
    }
}

impl Desktop {
    /// The card's quick actions, shown while the pointer is over it; its
    /// context menu offers the same ones from the keyboard.
    fn card_actions(
        &self,
        space: &str,
        card: &threadlane_desktop::BoardCard,
        group: &SharedString,
        cx: &Context<Self>,
    ) -> Div {
        let id = card.id;
        let small = |key: &str, label: &str| {
            button(SharedString::from(format!("card-{key}-{id}")))
                .small()
                .ghost()
                .tab_stop(false)
                .label(label.to_owned())
        };
        let mut row = h_flex()
            .gap(XS)
            .flex_wrap()
            .opacity(0.)
            .group_hover(group.clone(), |style| style.opacity(1.));
        if let Some(url) = card.review.clone() {
            row = row.child(
                small("review", "Open review")
                    .icon(AppIcon::ExternalLink)
                    .accessibility_label(format!("Open the pull request of {id}"))
                    .on_click(move |_, _, cx| cx.open_url(&url)),
            );
        }
        if card.can_retry {
            let space = space.to_owned();
            row = row.child(
                small("retry", "Retry")
                    .accessibility_label(format!("Retry {id}"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.retry_task(space.clone(), id, cx);
                    })),
            );
        }
        if card.can_cancel {
            let space = space.to_owned();
            row = row.child(
                small("cancel", "Cancel…")
                    .accessibility_label(format!("Cancel {id}"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.confirm_action(Consequence::CancelTask(space.clone(), id), window, cx);
                    })),
            );
        }
        if !card.reassign.is_empty() {
            let (space, agents, view) = (
                space.to_owned(),
                card.reassign.clone(),
                cx.entity().downgrade(),
            );
            row = row.child(
                small("reassign", "Reassign")
                    .dropdown_caret(true)
                    .accessibility_label(format!("Give {id} to another agent"))
                    .dropdown_menu(move |mut menu, _, _| {
                        for agent in &agents {
                            let (space, agent, view) = (space.clone(), agent.clone(), view.clone());
                            menu = menu.item(PopupMenuItem::new(agent.clone()).on_click(
                                move |_, _, cx| {
                                    let _gone = view.update(cx, |this, cx| {
                                        this.reassign_task(space.clone(), id, agent.clone(), cx);
                                    });
                                },
                            ));
                        }
                        menu
                    }),
            );
        }
        row
    }

    /// Makes the status change a card dropped on column `to` stands for, or
    /// says why the hub has none.
    fn drop_card(
        &mut self,
        drag: &BoardDrag,
        to: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match threadlane_desktop::board_move(drag.from, to) {
            Ok(threadlane_desktop::BoardMove::Stay) => {}
            Ok(threadlane_desktop::BoardMove::Retry) => {
                self.retry_task(drag.space.clone(), drag.id, cx);
            }
            Ok(threadlane_desktop::BoardMove::Cancel) => self.confirm_action(
                Consequence::CancelTask(drag.space.clone(), drag.id),
                window,
                cx,
            ),
            Err(why) => {
                self.state.report(threadlane_desktop::Activity::Failed(why));
                cx.notify();
            }
        }
    }
}
