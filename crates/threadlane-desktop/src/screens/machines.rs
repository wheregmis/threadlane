//! Task runners, their capacity, and worker setup. App access lives in Space settings.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::progress::Progress;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use threadlane_core::{
    ids::MachineId,
    model::{Machine, MachineStatus},
};
use threadlane_desktop::{
    Consequence, Destination, EmptyRegion, MachineRun, MachineUsage, Part, Reach, Space, When,
    count_form, login_hint,
};

use super::shell::left_color;
use super::{empty, gap_line, link};
use crate::components::{
    button, card, heading, icon_button, meta, page_header, section, status_badge, status_dot,
};
use crate::icons::{AppIcon, ProviderIcon};
use crate::tokens::{
    MD, READING_WIDTH, SCROLLBAR_GUTTER, SM, Status, TABULAR, TYPE_BODY, TYPE_SECTION, XL, XS, XXS,
};

/// Width of one account's usage meter.
const USAGE_METER_WIDTH: Rems = rems(12.5);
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

/// One account's meter: its mark and name, what is left, and a bar in the
/// colour of how much is left. Grey when the reading is too old to trust.
fn usage_meter(id: String, usage: &MachineUsage, note: bool, cx: &App) -> Div {
    let color = if usage.stale {
        cx.theme().muted_foreground
    } else {
        left_color(usage.left, cx)
    };
    v_flex()
        .w(USAGE_METER_WIDTH)
        .flex_none()
        .gap(XS)
        .child(
            h_flex()
                .gap(SM)
                .justify_between()
                .child(
                    h_flex()
                        .gap(SM)
                        .min_w_0()
                        .child(Icon::new(ProviderIcon(usage.backend)).small())
                        .child(div().text_size(TYPE_BODY).child(usage.provider)),
                )
                .child(
                    h_flex()
                        .gap(XS)
                        .flex_none()
                        .text_size(TYPE_BODY)
                        .font_weight(FontWeight::SEMIBOLD)
                        .font_features(TABULAR.clone())
                        .children(usage.stale.then(|| {
                            Icon::new(AppIcon::CircleAlert)
                                .size_3()
                                .text_color(cx.theme().warning)
                        }))
                        .child(format!("{}% left", usage.left)),
                ),
        )
        .child(
            Progress::new(SharedString::from(id))
                .value(f32::from(usage.left))
                .color(color)
                .accessibility_label(usage.label.clone()),
        )
        .children(note.then(|| meta(usage.note.clone(), cx).whitespace_normal()))
}

/// A machine's meters side by side, with when they were read said once
/// when every reading shares it.
fn usage_meters(key: &str, usage: &[MachineUsage], cx: &App) -> Option<Div> {
    let first = usage.first()?;
    let shared_note = usage.iter().all(|usage| usage.note == first.note);
    Some(
        v_flex()
            .gap(SM)
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_x(XL)
                    .gap_y(MD)
                    .children(usage.iter().map(|usage| {
                        usage_meter(
                            format!("usage-{key}-{}", usage.backend.as_str()),
                            usage,
                            !shared_note,
                            cx,
                        )
                    })),
            )
            .children(shared_note.then(|| meta(format!("Plan usage, read {}", first.note), cx))),
    )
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
            .disabled(!writable || self.machine_limit_saving || to.is_none())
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

    /// The limit error for one machine, under the row it belongs to.
    fn limit_error(&self, space: &str, id: MachineId, cx: &App) -> Option<Div> {
        self.machine_limit_error
            .as_ref()
            .filter(|(failed_space, failed_id, _)| failed_space == space && *failed_id == id)
            .map(|(_, _, error)| meta(error.clone(), cx).text_color(cx.theme().danger))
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

    /// This computer's hub, once: its plan usage, and per space it serves
    /// what it runs there and its task limit.
    fn this_computer(&self, when: &When, cx: &mut Context<Self>) -> Option<Div> {
        let memberships = self.state.local_hub();
        let (_, first) = *memberships.first()?;
        let status = memberships
            .iter()
            .map(|(_, machine)| machine.status)
            .find(|status| *status == MachineStatus::Online)
            .unwrap_or(first.status);
        let platform = first.capabilities.get("os").and_then(|os| os.as_str());
        let usage = memberships
            .iter()
            .map(|(space, machine)| self.state.machine_usage(&space.name, machine.id, when))
            .find(|usage| !usage.is_empty())
            .unwrap_or_default();
        let served = memberships.len();
        let subtitle = [
            Some(format!(
                "Runs the hub for {served} {}",
                count_form(served, "space", "spaces")
            )),
            platform.map(str::to_owned),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");
        let border = cx.theme().border;
        let mut spaces = v_flex();
        for (index, (space, machine)) in memberships.iter().enumerate() {
            let running = if space.reach == Reach::Reachable {
                running_tasks_label(space.machine_running_tasks(machine))
            } else {
                "Space unavailable".to_owned()
            };
            spaces = spaces.child(
                v_flex()
                    .px_4()
                    .py(SM)
                    .gap(XS)
                    .when(index > 0, |row| row.border_t_1().border_color(border))
                    .child(
                        h_flex()
                            .gap_4()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(space.name.clone()),
                            )
                            .child(meta(running, cx).font_features(TABULAR.clone()))
                            .child(self.limit_stepper(space, machine, cx))
                            .child(Self::details_button(&space.name, machine, cx)),
                    )
                    .children(self.limit_error(&space.name, machine.id, cx)),
            );
        }
        Some(
            v_flex()
                .rounded(cx.theme().radius)
                .border_1()
                .border_color(border)
                .bg(cx.theme().group_box)
                .child(
                    v_flex()
                        .gap_4()
                        .p_4()
                        .child(
                            h_flex()
                                .gap_3()
                                .child(
                                    h_flex()
                                        .flex_none()
                                        .justify_center()
                                        .size(rems(2.25))
                                        .rounded(cx.theme().radius)
                                        .bg(cx.theme().accent)
                                        .child(
                                            Icon::new(AppIcon::Monitor)
                                                .text_color(cx.theme().accent_foreground),
                                        ),
                                )
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .min_w_0()
                                        .child(
                                            h_flex()
                                                .gap_2()
                                                .child(
                                                    div()
                                                        .text_size(TYPE_SECTION)
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .child("This computer"),
                                                )
                                                .child(status_badge(
                                                    status.to_string(),
                                                    status.into(),
                                                    cx,
                                                )),
                                        )
                                        .child(meta(subtitle, cx)),
                                ),
                        )
                        .children(login_hint(first).map(|hint| {
                            meta(hint, cx)
                                .whitespace_normal()
                                .text_color(cx.theme().warning)
                        }))
                        .children(usage_meters("local", &usage, cx)),
                )
                .child(
                    v_flex()
                        .border_t_1()
                        .border_color(border)
                        .child(
                            div()
                                .px_4()
                                .pt_3()
                                .pb(XS)
                                .child(meta("Tasks it runs, by space", cx)),
                        )
                        .child(spaces.pb(XS)),
                ),
        )
    }

    /// A machine other than this computer: who it is, how it is doing, its
    /// limit, and its own plan usage when it reports any.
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
        let platform = machine.capabilities.get("os").and_then(|os| os.as_str());
        let state = match (machine.status, machine.last_seen) {
            (MachineStatus::Online, _) => None,
            (MachineStatus::Offline, Some(seen)) => {
                Some(format!("Offline, last seen {}", when.moment(seen)))
            }
            (status, _) => Some(capitalized(&status.to_string())),
        };
        let facts = [Some(role.to_owned()), platform.map(str::to_owned), state]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" · ");
        let active = matches!(
            machine.status,
            MachineStatus::Online | MachineStatus::Draining
        );
        let usage = self.state.machine_usage(&space.name, machine.id, when);
        let key = format!("{}-{}", space.name, machine.id);
        v_flex()
            .px_4()
            .py_3()
            .gap_3()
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
                            .child(status_dot(machine.status.into(), cx))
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
                            .gap_3()
                            .children(active.then(|| {
                                meta(
                                    running_tasks_label(space.machine_running_tasks(machine)),
                                    cx,
                                )
                                .font_features(TABULAR.clone())
                            }))
                            .child(self.limit_stepper(space, machine, cx))
                            .child(
                                h_flex()
                                    .gap(XXS)
                                    .children(remove)
                                    .child(Self::details_button(&space.name, machine, cx)),
                            ),
                    ),
            )
            .children(login_hint(machine).map(|hint| {
                meta(hint, cx)
                    .whitespace_normal()
                    .text_color(cx.theme().warning)
                    .pl(MACHINE_INSET)
            }))
            .children(
                self.limit_error(&space.name, machine.id, cx)
                    .map(|error| error.pl(MACHINE_INSET)),
            )
            .children(usage_meters(&key, &usage, cx).map(|meters| meters.pl(MACHINE_INSET)))
    }

    /// The model accounts tasks in this space draw on, each with the
    /// machines logged in to it and whether it is at its limit.
    fn model_accounts(space: &Space, when: &When, cx: &App) -> Div {
        v_flex()
            .px_4()
            .py_3()
            .gap_2()
            .child(
                h_flex()
                    .gap_2()
                    .items_baseline()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Model accounts"),
                    )
                    .child(meta("Tasks here run on these logins", cx)),
            )
            .children(space.accounts.iter().map(|account| {
                let machines = space.account_machines(account);
                let on = if machines.is_empty() {
                    "Not logged in on any machine".to_owned()
                } else {
                    format!("On {}", machines.join(", "))
                };
                let (state, status) = match account.cooldown_until.filter(|until| *until > when.now)
                {
                    Some(until) => (
                        format!("Limit reached until {}", when.moment(until)),
                        Status::Waiting,
                    ),
                    None if machines.is_empty() => ("Unused".to_owned(), Status::Idle),
                    None => ("Available".to_owned(), Status::Done),
                };
                h_flex()
                    .flex_wrap()
                    .gap_x_3()
                    .gap_y(XS)
                    .py(XS)
                    .child(
                        h_flex()
                            .flex_1()
                            .flex_basis(rems(14.))
                            .min_w_0()
                            .gap_3()
                            .child(
                                Icon::new(ProviderIcon(account.backend))
                                    .small()
                                    .text_color(cx.theme().muted_foreground),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .whitespace_normal()
                                    .child(account.label.clone()),
                            )
                            .child(meta(on, cx)),
                    )
                    .child(status_badge(state, status, cx))
            }))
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
        if let Some(computer) = self.this_computer(when, cx) {
            screen = screen.child(computer);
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

            let header = h_flex()
                .flex_wrap()
                .justify_between()
                .gap_x_4()
                .gap_y_1()
                .child(
                    h_flex()
                        .gap_3()
                        .min_w_0()
                        .items_baseline()
                        .child(section(space.name.clone()))
                        .children(availability.map(|label| meta(label, cx))),
                )
                .child({
                    let name = space.name.clone();
                    let open = self.enroll_space.as_ref() == Some(&name);
                    button(format!("add-machine-{name}"))
                        .outline()
                        .small()
                        .icon(if open { AppIcon::X } else { AppIcon::Plus })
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
                            this.enroll_space =
                                (this.enroll_space.as_ref() != Some(&name)).then(|| name.clone());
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
                });
            let mut part = v_flex()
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
            if self.enroll_space.as_ref() == Some(&space.name) {
                let mut form = v_flex()
                    .gap_2()
                    .p_4()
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
                part = part.child(rule(form));
            }
            if let Some(gap) = machine_gap {
                part = part.child(rule(gap_line(&gap, "machines", &space.name, cx).px_4()));
            } else if space.other_machines().next().is_none() {
                part = part.child(rule(
                    meta(
                        if space.machines.is_empty() {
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
            for machine in space.other_machines() {
                part = part.child(rule(self.machine_row(space, machine, when, cx)));
            }
            if !space.accounts.is_empty() {
                part = part.child(rule(Self::model_accounts(space, when, cx)));
            }
            screen = screen.child(v_flex().gap_3().child(header).child(part));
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
