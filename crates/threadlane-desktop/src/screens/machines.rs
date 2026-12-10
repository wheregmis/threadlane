//! Task runners, their capacity, and worker setup. App access lives in Space settings.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::DropdownMenu as _;
use gpui_kit::component::progress::Progress;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use threadlane_core::{
    ids::MachineId,
    model::{Machine, MachineStatus},
    time::Timestamp,
};
use threadlane_desktop::{
    Consequence, Destination, EmptyRegion, Login, MachineRun, MachineUsage, Part, Reach, Space,
    When, count_form, is_worker, login_hint, pause_hint, pause_label,
};

use super::shell::left_color;
use super::{empty, gap_line, link, menu_item};
use crate::components::{
    button, card, heading, icon_button, meta, page_header, section, status_badge, status_dot,
};
use crate::icons::{AppIcon, ProviderIcon};
use crate::tokens::{READING_WIDTH, SCROLLBAR_GUTTER, SM, Status, TABULAR, XS, XXS};

/// Width of a login's usage bar.
const USAGE_BAR_WIDTH: Rems = rems(8.);
/// How far a machine's details sit in from its row, past its status dot.
const MACHINE_INSET: Rems = rems(1.5);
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

fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

impl Desktop {
    /// Minus, the limit, plus: the task limit changed where it shows.
    fn limit_stepper(&self, space: &Space, machine: &Machine, cx: &mut Context<Self>) -> Div {
        let writable = space.limit_writable(machine);
        let slots = machine.max_parallel;
        let step = |direction: &'static str, icon, to: Option<u32>| {
            let space = space.name.clone();
            let id = machine.id;
            icon_button(
                format!("limit-{direction}-{space}-{id}"),
                icon,
                format!(
                    "{} task limit for {}",
                    if direction == "down" {
                        "Decrease"
                    } else {
                        "Increase"
                    },
                    machine.name
                ),
            )
            .tab_stop(true)
            .disabled(!writable || self.machine_saving || to.is_none())
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(slots) = to {
                    this.set_task_limit(space.clone(), id, slots, cx);
                }
            }))
        };
        h_flex()
            .flex_none()
            .gap(XS)
            .child(meta("Task limit", cx).mr(XS))
            .child(
                h_flex()
                    .rounded(cx.theme().radius)
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().background)
                    .child(step(
                        "down",
                        AppIcon::Minus,
                        slots.checked_sub(1).filter(|slots| *slots > 0),
                    ))
                    .child(
                        div()
                            .w(rems(1.5))
                            .text_center()
                            .font_weight(FontWeight::SEMIBOLD)
                            .font_features(TABULAR.clone())
                            .child(if slots == 0 {
                                "—".to_owned()
                            } else {
                                slots.to_string()
                            }),
                    )
                    .child(step("up", AppIcon::Plus, slots.checked_add(1))),
            )
    }

    /// Why the last change to one machine failed, under the row it belongs to.
    fn change_error(&self, space: &str, id: MachineId, cx: &App) -> Option<Div> {
        self.machine_error
            .as_ref()
            .filter(|(failed_space, failed_id, _)| failed_space == space && *failed_id == id)
            .map(|(_, _, error)| meta(error.clone(), cx).text_color(cx.theme().danger))
    }

    /// Pauses new tasks for a worker in this space, or resumes it. `None`
    /// for machines that cannot be paused.
    fn pause_button(
        &self,
        space: &Space,
        machine: &Machine,
        cx: &mut Context<Self>,
    ) -> Option<Button> {
        is_worker(machine).then(|| {
            let pausing = machine.pause.is_none();
            let (label, icon, action) = if pausing {
                ("Pause new tasks", AppIcon::Pause, "Pause new tasks on")
            } else {
                ("Resume", AppIcon::Play, "Resume new tasks on")
            };
            let id = machine.id;
            let name = space.name.clone();
            button(format!("pause-worker-{name}-{id}"))
                .small()
                .ghost()
                .icon(icon)
                .label(label)
                .accessibility_label(format!("{action} {} in {name}", machine.name))
                .tab_stop(true)
                .disabled(!space.pause_writable(machine) || self.machine_saving)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_worker_paused(name.clone(), id, pausing, cx);
                }))
        })
    }

    fn details_button(space: &str, machine: &Machine, cx: &mut Context<Self>) -> Button {
        let open = Screen::Machine {
            space: space.to_owned(),
            machine: machine.id,
        };
        icon_button(
            format!("machine-{space}-{}", machine.id),
            AppIcon::ChevronRight,
            format!("View details for {} in {space}", machine.name),
        )
        .tab_stop(true)
        .on_click(cx.listener(move |this, _, _, cx| this.go(open.clone(), cx)))
    }

    /// This computer's hub, once, with per space it serves what it runs
    /// there and its task limit.
    fn this_computer(&self, cx: &mut Context<Self>) -> Option<Div> {
        let memberships = self.state.local_hub();
        let (_, first) = *memberships.first()?;
        let status = memberships
            .iter()
            .map(|(_, machine)| machine.status)
            .find(|status| *status == MachineStatus::Online)
            .unwrap_or(first.status);
        let platform = first.capabilities.get("os").and_then(|os| os.as_str());
        let subtitle = ["Hub".to_owned()]
            .into_iter()
            .chain(platform.map(str::to_owned))
            .collect::<Vec<_>>()
            .join(" · ");
        let several = memberships.len() > 1;
        let mut block = v_flex()
            .px_4()
            .py_3()
            .gap_2()
            .child(
                h_flex()
                    .gap_3()
                    .child(status_dot(status.into(), cx))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap(XXS)
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("This computer"),
                            )
                            .child(meta(subtitle, cx)),
                    )
                    .children((!several).then(|| {
                        let (space, machine) = memberships[0];
                        self.machine_controls(space, machine, cx)
                    })),
            )
            .children(login_hint(first).map(|hint| {
                meta(hint, cx)
                    .whitespace_normal()
                    .text_color(cx.theme().warning)
                    .pl(MACHINE_INSET)
            }));
        if several {
            for (space, machine) in &memberships {
                block = block.child(
                    v_flex().pl(MACHINE_INSET).gap(XS).child(
                        h_flex()
                            .gap_3()
                            .child(
                                meta(format!("In {}", space.name), cx)
                                    .flex_1()
                                    .text_color(cx.theme().foreground),
                            )
                            .child(self.machine_controls(space, machine, cx)),
                    ),
                );
            }
        }
        for (space, machine) in &memberships {
            block = block.children(
                self.change_error(&space.name, machine.id, cx)
                    .map(|error| error.pl(MACHINE_INSET)),
            );
        }
        Some(block)
    }

    /// What a machine runs, its task limit, and the way to its details.
    fn machine_controls(&self, space: &Space, machine: &Machine, cx: &mut Context<Self>) -> Div {
        let active = matches!(
            machine.status,
            MachineStatus::Online | MachineStatus::Draining
        );
        h_flex()
            .flex_none()
            .gap_3()
            .children(active.then(|| {
                meta(
                    running_tasks_label(space.machine_running_tasks(machine)),
                    cx,
                )
                .font_features(TABULAR.clone())
            }))
            .child(self.limit_stepper(space, machine, cx))
            .child(Self::details_button(&space.name, machine, cx))
    }

    /// A machine other than this computer: who it is, which space it
    /// serves, how it is doing, and its limit.
    fn machine_row(
        &self,
        space: &Space,
        machine: &Machine,
        when: &When,
        cx: &mut Context<Self>,
    ) -> Div {
        let remove = (machine.app_paired && machine.status != MachineStatus::Revoked).then(|| {
            let action =
                Consequence::RevokeWorker(space.name.clone(), machine.id, machine.name.clone());
            icon_button(
                format!("remove-worker-{}-{}", space.name, machine.id),
                AppIcon::Trash,
                format!("Remove {} from {}…", machine.name, space.name),
            )
            .tab_stop(true)
            .on_click(cx.listener(move |this, _, window, cx| {
                this.confirm_action(action.clone(), window, cx)
            }))
        });
        let role = if machine.is_hub { "Hub" } else { "Worker" };
        let role = if self.state.spaces().len() > 1 {
            format!("{role} in {}", space.name)
        } else {
            role.to_owned()
        };
        let platform = machine.capabilities.get("os").and_then(|os| os.as_str());
        let state = match (machine.status, machine.last_seen) {
            (MachineStatus::Online, _) => None,
            (MachineStatus::Offline, Some(seen)) => {
                Some(format!("Offline, last seen {}", when.moment(seen)))
            }
            (status, _) => Some(capitalized(&status.to_string())),
        };
        let pause = machine
            .pause
            .filter(|_| machine.status != MachineStatus::Revoked);
        let facts = [
            Some(role),
            platform.map(str::to_owned),
            state,
            pause.map(|pause| pause_label(pause).to_owned()),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");
        let active = matches!(
            machine.status,
            MachineStatus::Online | MachineStatus::Draining
        );
        v_flex()
            .px_4()
            .py_3()
            .gap_2()
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_x_4()
                    .gap_y_2()
                    .child(
                        h_flex()
                            .flex_1()
                            .flex_basis(rems(14.))
                            .min_w_0()
                            .gap_3()
                            .child(status_dot(
                                match pause {
                                    Some(pause) if machine.status == MachineStatus::Online => {
                                        pause.into()
                                    }
                                    _ => machine.status.into(),
                                },
                                cx,
                            ))
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap(XXS)
                                    .child(
                                        div()
                                            .min_w_0()
                                            .whitespace_normal()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .when(!active, |name| {
                                                name.text_color(cx.theme().muted_foreground)
                                            })
                                            .child(machine.name.clone()),
                                    )
                                    .child(meta(facts, cx)),
                            ),
                    )
                    .child(
                        h_flex()
                            .gap(XXS)
                            .children(self.pause_button(space, machine, cx))
                            .children(remove)
                            .child(self.machine_controls(space, machine, cx)),
                    ),
            )
            .children(pause.map(|pause| {
                meta(pause_hint(pause), cx)
                    .whitespace_normal()
                    .pl(MACHINE_INSET)
            }))
            .children(login_hint(machine).map(|hint| {
                meta(hint, cx)
                    .whitespace_normal()
                    .text_color(cx.theme().warning)
                    .pl(MACHINE_INSET)
            }))
            .children(
                self.change_error(&space.name, machine.id, cx)
                    .map(|error| error.pl(MACHINE_INSET)),
            )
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
                .children(
                    detail
                        .pause
                        .map(|pause| status_badge(pause_label(pause).to_owned(), pause.into(), cx)),
                )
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
                .disabled(!detail.limit_writable || self.machine_saving || slots.is_none())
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
                    .children(self.machine_saving.then(|| meta("Saving…", cx))),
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
            .machine_error
            .as_ref()
            .filter(|(failed_space, failed_id, _)| failed_space == space && *failed_id == id)
        {
            capacity = capacity.child(meta(error.clone(), cx).text_color(cx.theme().danger));
        }
        if let Some(pause) = detail.pause {
            capacity = capacity.child(meta(pause_hint(pause), cx).whitespace_normal());
        }
        let pause_button = self.state.space(space).and_then(|known| {
            let machine = known.machines.iter().find(|machine| machine.id == id)?;
            self.pause_button(known, machine, cx)
        });
        capacity = capacity.children(pause_button.map(|button| button.self_start()));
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
        if self.machine_saving {
            return;
        }
        self.machine_saving = true;
        self.machine_error = None;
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
                this.machine_saving = false;
                match result {
                    Ok(()) => {
                        this.state.machine_slots_changed(&space, machine, slots);
                        this.refresh(cx);
                    }
                    Err(error) => {
                        this.machine_error = Some((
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

    fn set_worker_paused(
        &mut self,
        space: String,
        machine: MachineId,
        paused: bool,
        cx: &mut Context<Self>,
    ) {
        if self.machine_saving {
            return;
        }
        self.machine_saving = true;
        self.machine_error = None;
        let core = self.core.clone();
        self.run(
            async move {
                let result = core
                    .read()
                    .await
                    .set_worker_paused(Some(&space), machine, paused)
                    .await;
                (space, result)
            },
            move |this, (space, result), cx| {
                this.machine_saving = false;
                match result {
                    Ok(pause) => {
                        this.state.worker_pause_changed(&space, machine, pause);
                        this.refresh(cx);
                    }
                    Err(error) => {
                        let action = if paused { "pause" } else { "resume" };
                        this.machine_error = Some((
                            space,
                            machine,
                            format!(
                                "Could not {action} this worker. {}",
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
        let spaces = self.state.spaces();
        let local = self.state.local_hub();
        let others: Vec<(&Space, &Machine)> = spaces
            .iter()
            .flat_map(|space| space.other_machines().map(move |machine| (space, machine)))
            .collect();
        let is_online = |machine: &Machine| machine.status == MachineStatus::Online;
        let member = |machine: &Machine| machine.status != MachineStatus::Revoked;
        let total = usize::from(local.iter().any(|(_, machine)| member(machine)))
            + others.iter().filter(|(_, machine)| member(machine)).count();
        let online = usize::from(local.iter().any(|(_, machine)| is_online(machine)))
            + others
                .iter()
                .filter(|(_, machine)| is_online(machine))
                .count();
        // A space out of reach shows the machines it last reported, which
        // are no count of what is online now.
        let current = spaces
            .iter()
            .all(|space| space.reach == Reach::Reachable && space.gap(Part::Machines).is_none());
        let summary = [
            self.state
                .local_running_tasks()
                .map(|running| format!("{} on this computer", running_tasks_label(Some(running)))),
            (current && total > 0).then(|| {
                format!(
                    "{online} of {total} {} online",
                    count_form(total, "machine", "machines")
                )
            }),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>();
        let summary = (!summary.is_empty()).then(|| meta(summary.join(" · "), cx));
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
        if spaces.is_empty() {
            screen = screen.child(empty(EmptyRegion::Pairing, cx));
        } else {
            let mut computers = v_flex()
                .rounded(cx.theme().radius)
                .border_1()
                .border_color(border)
                .bg(cx.theme().group_box);
            // Rows after the first draw the rule between them.
            let mut rows = 0_usize;
            let mut rule = |row: Div| {
                rows += 1;
                if rows > 1 {
                    row.border_t_1().border_color(border)
                } else {
                    row
                }
            };
            if let Some(space) = spaces
                .iter()
                .find(|space| self.enroll_space.as_ref() == Some(&space.name))
            {
                computers = computers.child(rule(self.worker_setup(space, when, cx)));
            }
            if let Some(computer) = self.this_computer(cx) {
                computers = computers.child(rule(computer));
            }
            for (space, machine) in &others {
                computers = computers.child(rule(self.machine_row(space, machine, when, cx)));
            }
            let mut gaps = false;
            for space in spaces {
                if let Some(gap) = space.gap(Part::Machines) {
                    gaps = true;
                    computers = computers.child(rule(
                        v_flex()
                            .px_4()
                            .pt_3()
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(space.name.clone()),
                            )
                            .child(gap_line(&gap, "machines", &space.name, cx)),
                    ));
                }
            }
            if others.is_empty() && !gaps {
                computers = computers.child(rule(
                    meta(
                        if local.is_empty() {
                            EmptyRegion::Machines.sentence()
                        } else {
                            "No other computers yet. Add a worker to run tasks somewhere besides this computer."
                        },
                        cx,
                    )
                    .whitespace_normal()
                    .px_4()
                    .py_3(),
                ));
            }
            screen = screen.child(
                v_flex()
                    .gap_3()
                    .child(
                        h_flex()
                            .justify_between()
                            .gap_4()
                            .child(section("Computers"))
                            .child(self.add_worker_button(cx)),
                    )
                    .child(computers),
            );
            let logins = self.state.logins(when);
            if !logins.is_empty() {
                screen = screen.child(Self::logins(&logins, spaces.len() > 1, when, cx));
            }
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

    /// Opens worker setup: straight away with one space, after picking the
    /// space with several. Closes it while open.
    fn add_worker_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let names: Vec<String> = self
            .state
            .spaces()
            .iter()
            .map(|space| space.name.clone())
            .collect();
        let base = button("add-worker")
            .outline()
            .small()
            .disabled(self.worker_code_pending)
            .tab_stop(true);
        if let Some(open) = self
            .enroll_space
            .clone()
            .filter(|open| names.contains(open))
        {
            return base
                .icon(AppIcon::X)
                .label("Close setup")
                .accessibility_label(format!("Close worker setup for {open}"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.toggle_worker_setup(open.clone(), cx);
                }))
                .into_any_element();
        }
        let base = base.icon(AppIcon::Plus).label("Add worker");
        if let [only] = names.as_slice() {
            let only = only.clone();
            return base
                .accessibility_label(format!("Add worker to {only}"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.toggle_worker_setup(only.clone(), cx);
                }))
                .into_any_element();
        }
        let view = cx.entity().downgrade();
        base.accessibility_label("Add worker to a space")
            .dropdown_menu(move |mut menu, _, _| {
                for name in &names {
                    let name = name.clone();
                    menu = menu.item(menu_item(
                        &view,
                        format!("To {name}"),
                        move |this, _, cx| {
                            this.toggle_worker_setup(name.clone(), cx);
                        },
                    ));
                }
                menu
            })
            .into_any_element()
    }

    /// Each model login once: which machine uses it, what is left of its
    /// plan, and where it is at its limit.
    fn logins(logins: &[Login], several_spaces: bool, when: &When, cx: &App) -> Div {
        let border = cx.theme().border;
        let rows = logins.iter().enumerate().map(|(index, login)| {
            let on = if login.machines.is_empty() {
                "Not logged in on any machine".to_owned()
            } else {
                format!("On {}", login.machines.join(", "))
            };
            // A fresh reading needs no date; an old one says how old.
            let detail = match &login.read {
                Some(read) if login.stale => format!("{on} · usage read {read}"),
                _ => on,
            };
            // One badge per deadline; it names its spaces when only some of
            // the spaces that use the login are at their limit there.
            let mut deadlines: Vec<(Timestamp, Vec<&str>)> = Vec::new();
            for (space, until) in &login.limited {
                match deadlines.iter_mut().find(|(at, _)| at == until) {
                    Some((_, spaces)) => spaces.push(space),
                    None => deadlines.push((*until, vec![space])),
                }
            }
            let name_spaces = several_spaces && login.spaces.len() > 1;
            let limits = deadlines.into_iter().map(|(until, spaces)| {
                let at = format!("Limit reached until {}", when.moment(until));
                if name_spaces && spaces.len() < login.spaces.len() {
                    format!("{at} in {}", spaces.join(", "))
                } else {
                    at
                }
            });
            let color = if login.stale {
                cx.theme().muted_foreground
            } else {
                login
                    .left
                    .map_or(cx.theme().muted_foreground, |left| left_color(left, cx))
            };
            h_flex()
                .flex_wrap()
                .gap_x_4()
                .gap_y_2()
                .px_4()
                .py_3()
                .when(index > 0, |row| row.border_t_1().border_color(border))
                .child(
                    h_flex()
                        .flex_1()
                        .flex_basis(rems(14.))
                        .min_w_0()
                        .gap_3()
                        .child(Icon::new(ProviderIcon(login.backend)).flex_none())
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .gap(XXS)
                                .child(
                                    div()
                                        .min_w_0()
                                        .whitespace_normal()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(login.label.clone()),
                                )
                                .child(meta(detail, cx).whitespace_normal()),
                        ),
                )
                .children(limits.map(|limit| status_badge(limit, Status::Waiting, cx)))
                .children(login.left.map(|left| {
                    h_flex()
                        .flex_none()
                        .gap_3()
                        .child(
                            Progress::new(SharedString::from(format!("login-{index}")))
                                .value(f32::from(left))
                                .color(color)
                                .w(USAGE_BAR_WIDTH)
                                .accessibility_label(format!(
                                    "{} {}: {left}% left",
                                    login.provider, login.label
                                )),
                        )
                        .child(
                            h_flex()
                                .w(rems(4.5))
                                .justify_end()
                                .gap(XS)
                                .font_weight(FontWeight::SEMIBOLD)
                                .font_features(TABULAR.clone())
                                .children(login.stale.then(|| {
                                    Icon::new(AppIcon::CircleAlert)
                                        .size_3()
                                        .text_color(cx.theme().warning)
                                }))
                                .child(format!("{left}% left")),
                        )
                }))
        });
        v_flex().gap_3().child(section("Model accounts")).child(
            v_flex()
                .rounded(cx.theme().radius)
                .border_1()
                .border_color(border)
                .bg(cx.theme().group_box)
                .children(rows),
        )
    }

    /// The steps and one-time code for joining another computer to `space`.
    fn worker_setup(&self, space: &Space, when: &When, cx: &mut Context<Self>) -> Div {
        let mut form = v_flex()
            .gap_2()
            .p_4()
            .child(section(format!("Set up a worker for {}", space.name)))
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
                let scope = project_id.map_or_else(|| "pool".to_owned(), |id| id.to_string());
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
        form
    }

    fn toggle_worker_setup(&mut self, name: String, cx: &mut Context<Self>) {
        self.enroll_space = (self.enroll_space.as_ref() != Some(&name)).then(|| name.clone());
        self.worker_code = None;
        self.worker_code_error = None;
        self.worker_copied = None;
        self.worker_project_options = false;
        if self.enroll_space.is_some() {
            self.issue_worker_code(name, None, "all projects".into(), cx);
        }
        cx.notify();
    }
}
