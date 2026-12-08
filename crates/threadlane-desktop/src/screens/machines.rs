//! Task runners, their capacity, and worker setup. App access lives in Space settings.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::progress::Progress;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::*;
use threadlane_core::{ids::MachineId, model::MachineStatus};
use threadlane_desktop::{
    Consequence, Destination, EmptyRegion, MachineRun, MachineUsage, Part, Reach, When, count_form,
    login_hint,
};

use super::{empty, gap_line, link};
use crate::components::{
    button, card, heading, icon_button, meta, page_header, section, status_badge,
};
use crate::icons::AppIcon;
use crate::tokens::{READING_WIDTH, SCROLLBAR_GUTTER, SM, Status, TABULAR, XS};
use crate::{Desktop, Screen, Tab};

fn running_tasks_label(running: Option<usize>) -> String {
    running.map_or_else(
        || "Running task count unavailable".to_owned(),
        |count| format!("{count} {} running", count_form(count, "task", "tasks")),
    )
}

/// One backend's last usage reading on a machine, muted with a warning
/// icon when it is stale.
fn usage_line(usage: MachineUsage, cx: &App) -> Div {
    let line = h_flex().gap(XS).min_w_0().child(
        meta(usage.label, cx)
            .whitespace_normal()
            .font_features(TABULAR.clone()),
    );
    if usage.stale {
        line.child(
            Icon::new(AppIcon::CircleAlert)
                .size_3()
                .text_color(cx.theme().warning),
        )
    } else {
        line
    }
}

impl Desktop {
    pub(crate) fn machine(
        &self,
        space: &str,
        id: MachineId,
        when: &When,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut page = v_flex()
            .w_full()
            .max_w(READING_WIDTH)
            .mx_auto()
            .gap(SM)
            .child(
                button("back-to-machines")
                    .ghost()
                    .small()
                    .self_start()
                    .tab_stop(true)
                    .icon(AppIcon::ArrowLeft)
                    .label("All machines")
                    .on_click(cx.listener(|this, _, _, cx| this.go(Screen::Machines, cx))),
            );
        let Some(detail) = self.state.machine_detail(space, id, when) else {
            let gap = self
                .state
                .space(space)
                .and_then(|space| space.gap(Part::Machines));
            return v_flex()
                .flex_1()
                .min_h_0()
                .w_full()
                .id("machine-detail")
                .overflow_y_scrollbar()
                .child(
                    div()
                        .w_full()
                        .pr(SCROLLBAR_GUTTER)
                        .pb_4()
                        .child(page.child(match gap {
                            Some(gap) => gap_line(&gap, "the machine", space, cx),
                            None => empty(EmptyRegion::Machines, cx),
                        })),
                )
                .into_any_element();
        };
        let report = detail.report;
        page = page.child(heading(report.name)).child(
            h_flex()
                .gap(XS)
                .flex_wrap()
                .child(meta(space.to_owned(), cx))
                .child(status_badge(
                    detail.status.to_string(),
                    detail.status.into(),
                    cx,
                ))
                .children(detail.local.then(|| meta("This computer", cx)))
                .children(detail.platform.map(|platform| meta(platform, cx)))
                .children(
                    detail
                        .last_seen
                        .map(|seen| meta(format!("Last seen {seen}"), cx)),
                ),
        );
        let step = |name: &'static str, icon, slots: Option<u32>| {
            let space = space.to_owned();
            icon_button(name, icon, name.into())
                .tab_stop(true)
                .disabled(!detail.limit_writable || self.machine_limit_saving || slots.is_none())
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(slots) = slots {
                        this.set_task_limit(space.clone(), id, slots, cx);
                    }
                }))
        };
        let mut capacity = card(cx)
            .child(section(running_tasks_label(detail.running_tasks)))
            .children(detail.occupancy.map(|value| {
                let label = report.load.clone();
                v_flex().gap(XS).child(meta(label.clone(), cx)).child(
                    Progress::new("machine-occupancy")
                        .value(value)
                        .accessibility_label(label),
                )
            }))
            .child(
                h_flex()
                    .gap(SM)
                    .flex_wrap()
                    .child("Task limit")
                    .child(step(
                        "Decrease task limit",
                        AppIcon::Minus,
                        detail.slots.checked_sub(1).filter(|slots| *slots > 0),
                    ))
                    .child(
                        div()
                            .font_features(TABULAR.clone())
                            .child(if detail.slots == 0 {
                                "—".to_owned()
                            } else {
                                detail.slots.to_string()
                            }),
                    )
                    .child(step(
                        "Increase task limit",
                        AppIcon::Plus,
                        detail.slots.checked_add(1),
                    ))
                    .children(self.machine_limit_saving.then(|| meta("Saving…", cx))),
            );
        if detail.runner_slots > 0 {
            capacity = capacity.child(meta("Tasks and lead conversations share these slots.", cx));
        }
        if let Some(reason) = if detail.status == MachineStatus::Revoked {
            Some("This machine's access has been revoked.")
        } else if !detail.limit_writable {
            Some("Current capacity is unavailable. Reconnect to the space to edit the limit.")
        } else {
            None
        } {
            capacity = capacity.child(meta(reason, cx));
        }
        if let Some((_, _, error)) = self
            .machine_limit_error
            .as_ref()
            .filter(|(failed_space, failed_id, _)| failed_space == space && *failed_id == id)
        {
            capacity = capacity.child(meta(error.clone(), cx).text_color(cx.theme().danger));
        }
        page = page.child(capacity);
        match self.state.machine_runs(space, id) {
            Ok((active, recent)) => {
                for (title, rows, empty_region) in [
                    ("Running now", active, EmptyRegion::MachineActive),
                    ("Recent runs", recent, EmptyRegion::MachineRecent),
                ] {
                    page = page.child(section(title));
                    if rows.is_empty() {
                        page = page.child(empty(empty_region, cx));
                    }
                    page = page.children(rows.into_iter().map(|run| Self::machine_run(run, cx)));
                }
            }
            Err(gap) => {
                page = page
                    .child(section("Runs"))
                    .child(gap_line(&gap, "machine runs", space, cx))
            }
        }
        let usage = self.state.machine_usage(space, id, when);
        if !usage.is_empty() {
            page = page.child(section("Usage")).child(
                v_flex()
                    .gap(XS)
                    .children(usage.into_iter().map(|usage| usage_line(usage, cx))),
            );
        }
        let page = page
            .child(section("Tools"))
            .child(if detail.tools_reported {
                h_flex().gap(XS).flex_wrap().children(
                    report
                        .backends
                        .into_iter()
                        .chain([report.gh])
                        .map(|tool| status_badge(tool, Status::Idle, cx)),
                )
            } else {
                empty(EmptyRegion::Tools, cx)
            })
            .children((!detail.accounts.is_empty()).then(|| section("Model accounts")))
            .children(
                detail
                    .accounts
                    .into_iter()
                    .map(|account| status_badge(account, Status::Idle, cx)),
            );
        v_flex()
            .flex_1()
            .min_h_0()
            .w_full()
            .id("machine-detail")
            .overflow_y_scrollbar()
            .child(div().w_full().pr(SCROLLBAR_GUTTER).pb_4().child(page))
            .into_any_element()
    }

    fn set_task_limit(
        &mut self,
        space: String,
        machine: MachineId,
        slots: u32,
        cx: &mut Context<Self>,
    ) {
        if self.machine_limit_saving {
            return;
        }
        self.machine_limit_saving = true;
        self.machine_limit_error = None;
        let core = self.core.clone();
        self.run(
            async move {
                let result = core
                    .read()
                    .await
                    .set_machine_slots(Some(&space), machine, slots)
                    .await;
                (space, result)
            },
            move |this, (space, result), cx| {
                this.machine_limit_saving = false;
                match result {
                    Ok(()) => {
                        this.state.machine_slots_changed(&space, machine, slots);
                        this.refresh(cx);
                    }
                    Err(error) => {
                        this.machine_limit_error = Some((
                            space,
                            machine,
                            format!(
                                "Could not save the task limit. {}",
                                threadlane_desktop::describe(&error)
                            ),
                        ))
                    }
                }
            },
            cx,
        );
        cx.notify();
    }

    fn machine_run(run: &MachineRun, cx: &mut Context<Self>) -> Button {
        let screen = match &run.destination {
            Destination::Task(space, task) => Screen::Task {
                space: space.clone(),
                task: *task,
            },
            Destination::Lead(space, project) => Screen::Project {
                space: space.clone(),
                project: project.clone(),
                tab: Tab::Conversation,
            },
        };
        link(format!("machine-run-{}", run.id()), run.label.clone())
            .on_click(cx.listener(move |this, _, _, cx| this.go(screen.clone(), cx)))
    }

    pub(crate) fn machines(&self, when: &When, cx: &mut Context<Self>) -> AnyElement {
        let border = cx.theme().border;
        let summary = self.state.local_running_tasks().map(|running| {
            meta(
                format!("{} on this computer", running_tasks_label(Some(running))),
                cx,
            )
        });
        let actions = div().child(
            button("refresh-machines")
                .small()
                .ghost()
                .icon(AppIcon::RotateCcw)
                .label("Refresh")
                .accessibility_label("Refresh machines")
                .tab_stop(true)
                .on_click(cx.listener(|this, _, _, cx| this.refresh(cx))),
        );
        let mut screen = v_flex()
            .w_full()
            .max_w(READING_WIDTH)
            .gap_6()
            .child(page_header("Machines", summary, Some(actions)));
        if self.state.spaces().is_empty() {
            screen = screen.child(empty(EmptyRegion::Pairing, cx));
        }
        for space in self.state.spaces() {
            let machine_gap = space.gap(Part::Machines);
            let availability = if machine_gap.is_none() && !space.machines.is_empty() {
                Some(if space.reach == Reach::Reachable {
                    format!(
                        "{} of {} {} online",
                        space.online(),
                        space.machine_total(),
                        count_form(space.machine_total(), "machine", "machines")
                    )
                } else {
                    "Space unavailable. Showing last known machines.".to_owned()
                })
            } else {
                None
            };

            let mut part = v_flex()
                .rounded(cx.theme().radius)
                .border_1()
                .border_color(border)
                .child(
                    h_flex()
                        .flex_wrap()
                        .justify_between()
                        .gap_x_4()
                        .gap_y_1()
                        .px_4()
                        .py_3()
                        .bg(cx.theme().group_box)
                        .rounded_t(cx.theme().radius)
                        .child(section(space.name.clone()))
                        .children(availability.map(|label| meta(label, cx)))
                        .child({
                            let name = space.name.clone();
                            button(format!("add-machine-{name}"))
                                .outline()
                                .small()
                                .disabled(self.worker_code_pending)
                                .label(if self.enroll_space.as_ref() == Some(&name) {
                                    "Close setup"
                                } else {
                                    "Add worker"
                                })
                                .accessibility_label(if self.enroll_space.as_ref() == Some(&name) {
                                    format!("Close worker setup for {name}")
                                } else {
                                    format!("Add worker to {name}")
                                })
                                .tab_stop(true)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.enroll_space = (this.enroll_space.as_ref() != Some(&name))
                                        .then(|| name.clone());
                                    this.worker_code = None;
                                    this.worker_code_error = None;
                                    this.worker_copied = None;
                                    this.worker_project_options = false;
                                    if this.enroll_space.is_some() {
                                        this.issue_worker_code(
                                            name.clone(),
                                            None,
                                            "all projects".into(),
                                            cx,
                                        );
                                    }
                                    cx.notify();
                                }))
                        }),
                );
            if self.enroll_space.as_ref() == Some(&space.name) {
                let mut form = v_flex()
                    .gap_2()
                    .p_4()
                    .border_t_1()
                    .border_color(border)
                    .child(section("Set up a worker"))
                    .child(meta("A worker is another computer that runs tasks for this space. By default it can run tasks for all projects.", cx));
                let mut projects = h_flex().gap_2().flex_wrap();
                let mut has_projects = false;
                for project in space.projects.iter().filter(|p| !p.archived) {
                    has_projects = true;
                    let name = space.name.clone();
                    let project_name = project.name.clone();
                    let project_id = project.id;
                    projects = projects.child(
                        button(format!("worker-project-{name}-{project_id}"))
                            .small()
                            .outline()
                            .label(project_name.clone())
                            .accessibility_label(format!("Create worker code for {project_name}"))
                            .disabled(self.worker_code_pending)
                            .tab_stop(true)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.issue_worker_code(
                                    name.clone(),
                                    Some(project_id),
                                    project_name.clone(),
                                    cx,
                                );
                            })),
                    );
                }
                if has_projects {
                    form = form
                        .child(
                            button(format!("worker-options-{}", space.name))
                                .ghost()
                                .small()
                                .self_start()
                                .tab_stop(true)
                                .label(if self.worker_project_options {
                                    "Hide project options"
                                } else {
                                    "Limit to one project…"
                                })
                                .disabled(self.worker_code_pending)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.worker_project_options = !this.worker_project_options;
                                    cx.notify();
                                })),
                        )
                        .children(self.worker_project_options.then(|| {
                            let name = space.name.clone();
                            v_flex().gap(XS).child(projects).child(
                                button(format!("worker-all-{name}"))
                                    .ghost()
                                    .small()
                                    .self_start()
                                    .tab_stop(true)
                                    .label("Use all projects")
                                    .disabled(self.worker_code_pending)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.issue_worker_code(
                                            name.clone(),
                                            None,
                                            "all projects".into(),
                                            cx,
                                        );
                                    })),
                            )
                        }));
                }
                if self.worker_code_pending {
                    form = form.child(meta("Creating a worker code…", cx));
                }
                if let Some(error) = &self.worker_code_error {
                    form = form.child(meta(error.clone(), cx).text_color(cx.theme().danger));
                }
                if let Some((project_id, title, code)) = &self.worker_code
                    && code.space == space.name
                {
                    if code.expires_at <= when.now {
                        form = form.child(meta(
                            "Worker code expired. Close setup and open it again for a new code.",
                            cx,
                        ));
                    } else {
                        let secret = code.code.clone();
                        let namespace = secret.split('-').nth(1).unwrap_or_default();
                        let scope =
                            project_id.map_or_else(|| "pool".to_owned(), |id| id.to_string());
                        let hub_short = namespace.chars().take(8).collect::<String>();
                        let invitation = code.expires_at.as_millis();
                        let command = format!(
                            "threadlane-hub --data-dir ~/.local/share/threadlane/worker-{hub_short}-{scope}-{invitation} worker-join"
                        );
                        let copy_action = |id: &'static str, label, value: String| {
                            button(format!("copy-worker-{id}-{}", space.name))
                                .small()
                                .outline()
                                .label(if self.worker_copied == Some(id) {
                                    "Copied"
                                } else {
                                    label
                                })
                                .accessibility_label(label)
                                .tab_stop(true)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(value.clone()));
                                    this.worker_copied = Some(id);
                                    cx.notify();
                                }))
                        };
                        form = form.child(
                            card(cx)
                                .gap_2()
                                .child(section(format!("Worker code for {title}")))
                                .child(meta("1. On the other computer, run this in a terminal with threadlane-hub installed.", cx))
                                .child(div().whitespace_normal().font_family(cx.theme().mono_font_family.clone())
                                    .child(command.clone()))
                                .child(copy_action("command", "Copy command", command))
                                .child(meta("2. Paste the worker code at the prompt. Leave the terminal running.", cx))
                                .child(copy_action("code", "Copy worker code", secret))
                                .child(meta("3. Look for the worker in this space’s machine list. Select Refresh if it has not appeared yet.", cx))
                                .child(meta(format!("One-time code · expires at {}", when.time(code.expires_at)), cx)),
                        );
                    }
                }
                part = part.child(form);
            }
            if let Some(gap) = machine_gap {
                part = part.child(gap_line(&gap, "machines", &space.name, cx).px_4().py_3());
            } else if space.machines.is_empty() {
                part = part.child(meta(EmptyRegion::Machines.sentence(), cx).px_4().py_3());
            }
            for machine in &space.machines {
                let open = Screen::Machine {
                    space: space.name.clone(),
                    machine: machine.id,
                };
                let remove = if machine.app_paired && machine.status != MachineStatus::Revoked {
                    let action = Consequence::RevokeWorker(
                        space.name.clone(),
                        machine.id,
                        machine.name.clone(),
                    );
                    Some(
                        button(format!("remove-worker-{}-{}", space.name, machine.id))
                            .small()
                            .ghost()
                            .label("Remove paired machine…")
                            .tab_stop(true)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.confirm_action(action.clone(), window, cx)
                            })),
                    )
                } else {
                    None
                };
                let task_limit = if machine.max_parallel > 0 {
                    format!("Task limit {}", machine.max_parallel)
                } else {
                    "Task limit".to_owned()
                };
                let last_seen = machine
                    .last_seen
                    .filter(|_| machine.status == MachineStatus::Offline)
                    .map(|seen| format!("Last seen {}", when.moment(seen)));
                let role = if machine.is_hub {
                    if space.is_local_machine(machine) {
                        "Hub on this computer"
                    } else {
                        "Hub"
                    }
                } else {
                    "Worker"
                };
                let platform = machine.capabilities.get("os").and_then(|os| os.as_str());
                let usage = self.state.machine_usage(&space.name, machine.id, when);
                let usage = (!usage.is_empty()).then(|| {
                    h_flex()
                        .w_full()
                        .flex_wrap()
                        .gap_x_3()
                        .gap_y_1()
                        .pl(rems(2.25))
                        .children(usage.into_iter().map(|usage| usage_line(usage, cx)))
                });
                let hint = login_hint(machine);
                part = part.child(
                    h_flex()
                        .flex_wrap()
                        .gap_x_4()
                        .gap_y_2()
                        .px_4()
                        .py_3()
                        .border_t_1()
                        .border_color(border)
                        .child(
                            h_flex()
                                .flex_1()
                                .flex_basis(rems(10.))
                                .min_w_0()
                                .gap_3()
                                .child(
                                    Icon::new(AppIcon::Monitor)
                                        .text_color(cx.theme().muted_foreground)
                                        .flex_none(),
                                )
                                .child(
                                    v_flex()
                                        .min_w_0()
                                        .gap_1()
                                        .child(
                                            div()
                                                .whitespace_normal()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .child(machine.name.clone()),
                                        )
                                        .child(
                                            h_flex()
                                                .flex_wrap()
                                                .gap_x_2()
                                                .child(meta(role, cx))
                                                .children(
                                                    platform.map(|os| meta(os.to_owned(), cx)),
                                                )
                                                .children(last_seen.map(|seen| meta(seen, cx))),
                                        )
                                        .children(hint.map(|hint| {
                                            meta(hint, cx)
                                                .whitespace_normal()
                                                .text_color(cx.theme().warning)
                                        })),
                                ),
                        )
                        .child(
                            h_flex()
                                .flex_wrap()
                                .gap_2()
                                .child(status_badge(
                                    machine.status.to_string(),
                                    machine.status.into(),
                                    cx,
                                ))
                                .child(meta(
                                    running_tasks_label(space.machine_running_tasks(machine)),
                                    cx,
                                ))
                                .children(remove)
                                .child(
                                    button(format!("machine-{}-{}", space.name, machine.id))
                                        .small()
                                        .outline()
                                        .label(task_limit.clone())
                                        .child(Icon::new(AppIcon::ChevronRight).size_4())
                                        .tooltip("View machine details")
                                        .accessibility_label(format!(
                                            "View details for {} in {}. {role}, {}. {task_limit}.",
                                            machine.name, space.name, machine.status,
                                        ))
                                        .tab_stop(true)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.go(open.clone(), cx)
                                        })),
                                ),
                        )
                        .children(usage),
                );
            }

            if !space.accounts.is_empty() {
                part = part.child(
                    v_flex()
                        .gap_2()
                        .border_t_1()
                        .border_color(border)
                        .p_4()
                        .child(section("Model accounts"))
                        .children(space.accounts.iter().map(|account| {
                            let limit = account
                                .cooldown_until
                                .filter(|until| *until > when.now)
                                .map_or_else(
                                    || "Available".to_owned(),
                                    |until| format!("Limit reached until {}", when.moment(until)),
                                );
                            h_flex()
                                .flex_wrap()
                                .gap_2()
                                .child(account.label.clone())
                                .child(meta(account.backend.to_string(), cx))
                                .child(meta(limit, cx))
                        })),
                );
            }

            screen = screen.child(part);
        }
        v_flex()
            .flex_1()
            .min_h_0()
            .w_full()
            .id("machines")
            .overflow_y_scrollbar()
            .child(
                div()
                    .w_full()
                    .pr(SCROLLBAR_GUTTER)
                    .pb_4()
                    .child(screen.mx_auto()),
            )
            .into_any_element()
    }
}
