//! An agent's edit view, opened from its row on the Team screen: name,
//! role, backends, a model per backend, and the instructions with a
//! Markdown preview; beside it, where the agent is bound. "Delete agent…"
//! asks for the typed name, as project deletion does.

use std::sync::Arc;

use gpui_kit::component::button::{ButtonGroup, ButtonVariants as _};
use gpui_kit::component::input::{InputState, Textarea};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _, WindowExt as _, h_flex,
    v_flex,
};
use gpui_kit::*;
use threadlane_core::backend::{ModelChoice, split_effort};
use threadlane_core::model::BackendKind;
use threadlane_core::worker_skills::Availability;
use threadlane_desktop::{Activity, AgentEdit, AgentFields, BACKENDS, Tab, describe};

use super::project::mode_name;
use crate::components::{button, card, field, meta, page_header, section};
use crate::icons::AppIcon;
use crate::tokens::{
    FIELD_RADIUS, FORM_WIDTH, LG, MD, ROW_RADIUS, SCROLLBAR_GUTTER, SM, Status, TYPE_BODY, XS,
};
use crate::{Desktop, Screen};

/// Backend order and per-backend models, shared by the create and edit forms.
#[allow(
    clippy::too_many_arguments,
    reason = "the form, its space and its fields"
)]
pub(super) fn backend_picker(
    this: &Desktop,
    space: &str,
    id: &'static str,
    picked: usize,
    saved_label: Option<String>,
    model_backends: &[BackendKind],
    inputs: &[Entity<InputState>],
    on_pick: fn(&mut Desktop, usize),
    cx: &mut Context<Desktop>,
) -> Div {
    let kinds = BACKENDS.get(picked).map_or(&[][..], |(_, kinds)| *kinds);
    let view = cx.entity().downgrade();
    let backend =
        |label: &'static str, current: SharedString, choices: Vec<(SharedString, usize)>| {
            let view = view.clone();
            h_flex().gap(SM).child(meta(label, cx)).child(
                button(SharedString::from(format!("{id}-{label}")))
                    .outline()
                    .label(current.clone())
                    .dropdown_caret(true)
                    .accessibility_label(format!("{label}, {current}"))
                    .dropdown_menu(move |mut menu, _, _| {
                        for (name, index) in &choices {
                            let (view, index) = (view.clone(), *index);
                            menu = menu.item(
                                PopupMenuItem::new(name.clone())
                                    .checked(*name == current)
                                    .on_click(move |_, _, cx| {
                                        let _ = view.update(cx, |this, cx| {
                                            on_pick(this, index);
                                            cx.notify();
                                        });
                                    }),
                            );
                        }
                        menu
                    }),
            )
        };
    let model = |kind: BackendKind| {
        let index = BackendKind::ALL
            .iter()
            .position(|known| *known == kind)
            .unwrap();
        model_picker(
            this,
            space,
            &format!("{id}-{kind}"),
            Some(kind),
            (kind.as_str(), true),
            ("Default model", false),
            &inputs[index],
            cx,
        )
    };
    let preferred = kinds.first();
    let mut choices: Vec<_> = BACKENDS
        .iter()
        .enumerate()
        .filter(|(_, (_, order))| order.is_empty() || order.len() == kinds.len().max(1))
        .map(|(index, (_, order))| {
            (
                order.first().map_or("Any backend", |k| k.as_str()).into(),
                index,
            )
        })
        .collect();
    let mut current = SharedString::from(preferred.map_or("Any backend", |k| k.as_str()));
    if let Some(label) = saved_label {
        let label = SharedString::from(label);
        if picked == BACKENDS.len() {
            current = label.clone();
        }
        choices.push((label, BACKENDS.len()));
    }
    let syncing = this.state.models_syncing;
    let sync_space = space.to_owned();
    let mut rows = v_flex().gap(SM).child(
        h_flex()
            .justify_between()
            .items_center()
            .gap(SM)
            .child(backend("Preferred backend", current, choices))
            .child(
                button(SharedString::from(format!("{id}-sync-models")))
                    .small()
                    .ghost()
                    .label(if syncing {
                        "Syncing models…"
                    } else {
                        "Sync models"
                    })
                    .disabled(syncing)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.sync_models(sync_space.clone(), cx);
                    })),
            ),
    );
    let unavailable = this.state.models_unavailable(space);
    if !unavailable.is_empty() {
        let names = unavailable
            .iter()
            .map(|kind| format!("{kind}: could not list models"))
            .collect::<Vec<_>>()
            .join("; ");
        rows = rows.child(meta(
            format!("{names}; showing the last synced models."),
            cx,
        ));
    }
    if let Some(first) = preferred {
        let choices = BACKENDS
            .iter()
            .enumerate()
            .filter(|(_, (_, order))| order.first() == preferred)
            .map(|(index, (_, order))| (order.get(1).map_or("None", |k| k.as_str()).into(), index))
            .collect();
        rows = rows.child(model(*first)).child(backend(
            "Fallback backend",
            kinds.get(1).map_or("None", |k| k.as_str()).into(),
            choices,
        ));
        if let Some(second) = kinds.get(1) {
            rows = rows.child(model(*second));
        }
    } else {
        for kind in model_backends {
            rows = rows.child(model(*kind));
        }
    }
    rows
}

/// One backend's model menu, as the agent forms show it: the models the
/// hub listed for `kind` (none for any backend), a custom model ID, and an
/// effort menu when the model offers efforts. `blank` names the empty
/// value; `name` names the row to assistive tech, and is shown as
/// "`name` model" when `labelled`; `id` prefixes its element ids. Every
/// control is disabled while `disabled`, such as during a save.
#[allow(
    clippy::too_many_arguments,
    reason = "the form, its space, its row and its field"
)]
pub(super) fn model_picker(
    this: &Desktop,
    space: &str,
    id: &str,
    kind: Option<BackendKind>,
    (name, labelled): (&str, bool),
    (blank, disabled): (&'static str, bool),
    input: &Entity<InputState>,
    cx: &App,
) -> Div {
    let name = name.to_owned();
    let listed: Arc<[ModelChoice]> = kind
        .and_then(|kind| this.state.models(space)?.get(&kind))
        .map_or_else(|| Arc::from([]), |listed| listed.as_slice().into());
    let value = input.read(cx).value();
    let (chosen, effort) = split_effort(&value);
    let (chosen, effort) = (chosen.to_owned(), effort.map(str::to_owned));
    let known = listed.iter().find(|model| model.id == chosen);
    let current = match known {
        _ if chosen.is_empty() => SharedString::from(blank),
        Some(model) => model.name.clone().into(),
        None => chosen.clone().into(),
    };
    let efforts: Arc<[String]> =
        known.map_or_else(|| Arc::from([]), |m| m.efforts.as_slice().into());
    let target = input.clone();
    let mut row = h_flex()
        .gap(SM)
        .children(labelled.then(|| meta(format!("{name} model"), cx)))
        .child({
            let (listed, chosen, effort) = (listed.clone(), chosen.clone(), effort.clone());
            let custom: SharedString = name.clone().into();
            button(SharedString::from(format!("{id}-models")))
                .outline()
                .label(current.clone())
                .dropdown_caret(true)
                .disabled(disabled)
                .accessibility_label(format!("{name} model, {current}"))
                .dropdown_menu(move |mut menu, _, _| {
                    let default = target.clone();
                    menu = menu.item(
                        PopupMenuItem::new(blank)
                            .checked(chosen.is_empty())
                            .on_click(move |_, window, cx| {
                                default.update(cx, |input, cx| input.set_value("", window, cx));
                                window.refresh();
                            }),
                    );
                    for model in listed.iter() {
                        let target = target.clone();
                        // Keep the effort when the new model offers it too.
                        let value = match &effort {
                            Some(effort) if model.efforts.contains(effort) => {
                                format!("{}#{effort}", model.id)
                            }
                            _ => model.id.clone(),
                        };
                        menu = menu.item(
                            PopupMenuItem::new(model.name.clone())
                                .checked(chosen == model.id)
                                .on_click(move |_, window, cx| {
                                    let value = value.clone();
                                    target.update(cx, |input, cx| {
                                        input.set_value(value, window, cx);
                                    });
                                    window.refresh();
                                }),
                        );
                    }
                    let (target, custom) = (target.clone(), custom.clone());
                    menu.separator().item(
                        PopupMenuItem::new("Custom model ID…")
                            .checked(
                                !chosen.is_empty()
                                    && !listed.iter().any(|model| model.id == chosen),
                            )
                            .on_click(move |_, window, cx| {
                                custom_model(&custom, target.clone(), window, cx);
                            }),
                    )
                })
        });
    if !efforts.is_empty() || effort.is_some() {
        let target = input.clone();
        let label = SharedString::from(effort.clone().unwrap_or_else(|| "Default effort".into()));
        row = row.child(
            button(SharedString::from(format!("{id}-effort")))
                .outline()
                .label(label.clone())
                .dropdown_caret(true)
                .disabled(disabled)
                .accessibility_label(format!("{name} effort, {label}"))
                .dropdown_menu(move |mut menu, _, _| {
                    for level in std::iter::once(None).chain(efforts.iter().map(Some)) {
                        let target = target.clone();
                        let value = level
                            .map_or_else(|| chosen.clone(), |level| format!("{chosen}#{level}"));
                        menu = menu.item(
                            PopupMenuItem::new(
                                level.cloned().unwrap_or_else(|| "Default effort".into()),
                            )
                            .checked(level == effort.as_ref())
                            .on_click(move |_, window, cx| {
                                let value = value.clone();
                                target.update(cx, |input, cx| {
                                    input.set_value(value, window, cx);
                                });
                                window.refresh();
                            }),
                        );
                    }
                    menu
                }),
        );
    }
    row
}

fn custom_model(name: &str, target: Entity<InputState>, window: &mut Window, cx: &mut App) {
    let title = format!("Custom {name} model");
    let value = target.read(cx).value();
    let draft = cx.new(|cx| {
        let mut input = InputState::new(window, cx).placeholder("Model ID");
        input.set_value(value, window, cx);
        input
    });
    let focus = draft.focus_handle(cx);
    window.open_alert_dialog(cx, move |dialog, _, _| {
        let (draft, target) = (draft.clone(), target.clone());
        dialog
            .confirm()
            .title(title.clone())
            .child(field(&draft))
            .ok_text("Use model")
            .on_ok(move |_, window, cx| {
                let value = draft.read(cx).value().trim().to_owned();
                target.update(cx, |input, cx| input.set_value(value, window, cx));
                window.refresh();
                true
            })
    });
    window.on_next_frame(move |window, cx| focus.focus(window, cx));
}

impl Desktop {
    pub(super) fn playbook_picker(
        &self,
        space: &str,
        editing: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let picked = if editing && let Some(edit) = self.state.agent_edit() {
            &edit.playbooks
        } else {
            &self.state.agent_form().playbooks
        };
        let space_skills = self.state.space_skills(space);
        let manage_space = space.to_owned();
        let header = h_flex()
            .justify_between()
            .items_center()
            .gap(SM)
            .child(meta("Skills", cx))
            .child(
                button(SharedString::from(format!("manage-skills-{editing}")))
                    .small()
                    .ghost()
                    .icon(AppIcon::BookOpen)
                    .label("Manage skills")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_skill(manage_space.clone(), None, cx);
                    })),
            );
        if space_skills.is_empty() && picked.is_empty() {
            return v_flex().gap(XS).child(header).child(meta(
                if self.state.skills_loading(space) {
                    "Loading space skills…"
                } else {
                    "No space skills yet — create reusable playbooks in Team → Skills."
                },
                cx,
            ));
        }
        let mut chips = h_flex().gap(XS).flex_wrap();
        for skill in space_skills {
            let slug = skill.slug.clone();
            let attached = picked.iter().any(|s| s == &slug);
            let toggle_slug = slug.clone();
            chips = chips.child({
                let mut chip = button(SharedString::from(format!(
                    "agent-playbook-{editing}-{slug}"
                )))
                .small()
                .outline()
                .selected(attached);
                if attached {
                    chip = chip.icon(AppIcon::Check);
                }
                chip.label(skill.title.clone())
                    .tooltip(format!("/skill:{slug} — click to toggle"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let list = if editing {
                            let Some(edit) = this.state.agent_edit_mut() else {
                                return;
                            };
                            &mut edit.playbooks
                        } else {
                            &mut this.state.agent_form_mut().playbooks
                        };
                        if let Some(at) = list.iter().position(|s| s == &toggle_slug) {
                            list.remove(at);
                        } else {
                            list.push(toggle_slug.clone());
                        }
                        cx.notify();
                    }))
            });
        }
        // Keep any attached slug whose skill file is missing removable.
        for slug in picked {
            if !space_skills.iter().any(|s| &s.slug == slug) {
                let toggle_slug = slug.clone();
                chips = chips.child(
                    button(SharedString::from(format!(
                        "agent-playbook-missing-{editing}-{slug}"
                    )))
                    .small()
                    .outline()
                    .selected(true)
                    .icon(AppIcon::X)
                    .label(format!("{slug} (missing)"))
                    .tooltip("This skill file is not present; click to detach.")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let list = if editing {
                            let Some(edit) = this.state.agent_edit_mut() else {
                                return;
                            };
                            &mut edit.playbooks
                        } else {
                            &mut this.state.agent_form_mut().playbooks
                        };
                        list.retain(|s| s != &toggle_slug);
                        cx.notify();
                    })),
                );
            }
        }
        v_flex().gap(XS).child(header).child(chips)
    }

    pub(super) fn skill_picker(&self, editing: bool, cx: &mut Context<Self>) -> Div {
        let form = self.state.agent_form();
        let (picked, catalog) = if editing && let Some(edit) = self.state.agent_edit() {
            (&edit.skills, &edit.installed_skills)
        } else {
            (&form.skills, &form.installed_skills)
        };
        let (installed, unavailable) = match catalog {
            Some(Ok((list, unavailable))) => (Some(list), unavailable.as_slice()),
            _ => (None, &[][..]),
        };
        let mut choices = installed.cloned().unwrap_or_default();
        let on_workers = match self.state.agent_edit() {
            Some(edit) if editing => edit.worker_listed_skills(),
            _ => Vec::new(),
        };
        for skill in on_workers.iter().chain(picked) {
            if !choices.contains(skill) {
                choices.push(skill.clone());
            }
        }
        let note = match catalog {
            None => Some("Loading installed skills…".to_owned()),
            Some(Err(e)) => Some(format!("Could not list installed skills: {e}")),
            Some(Ok((_, unavailable))) if !unavailable.is_empty() => Some(format!(
                "Could not list {} skills.",
                unavailable
                    .iter()
                    .map(|b| b.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            )),
            Some(Ok((list, _))) if list.is_empty() => {
                Some("No personal skills installed on this hub.".into())
            }
            _ => None,
        };
        let mut choices_row = h_flex().gap(SM).flex_wrap();
        for kind in BackendKind::ALL {
            let view = cx.entity().downgrade();
            let choices: Vec<_> = choices
                .iter()
                .filter(|s| s.backend == *kind)
                .map(|s| {
                    let missing = installed.is_some_and(|list| !list.contains(s))
                        && !unavailable.contains(kind);
                    let label = if missing {
                        format!("{} (missing on hub)", s.name)
                    } else {
                        s.name.clone()
                    };
                    (s.clone(), label, picked.contains(s))
                })
                .collect();
            let count = picked.iter().filter(|s| s.backend == *kind).count();
            choices_row = choices_row.child(
                button(SharedString::from(format!(
                    "profile-skills-{editing}-{kind}"
                )))
                .small()
                .outline()
                .label(format!("{kind} skills ({count})"))
                .dropdown_caret(true)
                .disabled(choices.is_empty())
                .dropdown_menu(move |mut menu, _, _| {
                    for (skill, label, selected) in &choices {
                        let (skill, view) = (skill.clone(), view.clone());
                        menu = menu.item(
                            PopupMenuItem::new(label.clone())
                                .checked(*selected)
                                .on_click(move |_, _, cx| {
                                    let _ = view.update(cx, |this, cx| {
                                        let picked = if editing {
                                            let Some(edit) = this.state.agent_edit_mut() else {
                                                return;
                                            };
                                            &mut edit.skills
                                        } else {
                                            &mut this.state.agent_form_mut().skills
                                        };
                                        if picked.contains(&skill) {
                                            picked.retain(|s| s != &skill)
                                        } else {
                                            picked.push(skill.clone())
                                        }
                                        cx.notify();
                                    });
                                }),
                        );
                    }
                    menu
                }),
            );
        }
        v_flex()
            .gap(XS)
            .child(meta("Task skills", cx))
            .child(choices_row)
            .children(note.map(|note| meta(note, cx)))
    }

    /// "Skill availability" (#882): for each eligible worker, whether it can
    /// resolve each picked skill, as its last report says. Read-only.
    fn skill_availability(&self, edit: &AgentEdit, cx: &mut Context<Self>) -> Div {
        let mut body = v_flex().gap(XS).child(meta("Skill availability", cx));
        if edit.skills.is_empty() {
            return body.child(meta("Pick a task skill to see which workers have it.", cx));
        }
        if edit.worker_skills.is_empty() {
            return body.child(meta("Waiting for the agent's project assignments…", cx));
        }
        let several = edit.worker_skills.len() > 1;
        for entry in &edit.worker_skills {
            let project = entry.project.as_deref().unwrap_or("General");
            if several {
                body = body.child(
                    div()
                        .text_size(TYPE_BODY)
                        .font_weight(FontWeight::MEDIUM)
                        .child(project.to_owned()),
                );
            }
            let workers = match &entry.workers {
                None => {
                    body = body.child(meta("Asking the workers…", cx));
                    continue;
                }
                Some(Err(error)) => {
                    body = body.child(meta(format!("Could not read worker skills: {error}"), cx));
                    continue;
                }
                Some(Ok(workers)) => workers,
            };
            if workers.is_empty() {
                body = body.child(meta(
                    format!("No worker can take new tasks of {project}."),
                    cx,
                ));
                continue;
            }
            for line in edit.worker_lines(workers) {
                let name = if line.is_hub {
                    format!("{} (hub)", line.worker)
                } else {
                    line.worker.clone()
                };
                let mut row = h_flex()
                    .gap(SM)
                    .flex_wrap()
                    .items_center()
                    .child(div().text_size(TYPE_BODY).min_w_32().child(name));
                for (skill, availability) in line.skills {
                    let status = match availability {
                        Availability::Available => Status::Done,
                        Availability::Missing => Status::Failed,
                        Availability::Unknown(_) => Status::Idle,
                    };
                    let id = SharedString::from(format!(
                        "skill-availability-{project}-{}-{}-{}",
                        line.worker, skill.backend, skill.name
                    ));
                    row = row.child(
                        div()
                            .id(id)
                            .text_size(TYPE_BODY)
                            .text_color(status.text(cx.theme()))
                            .child(format!(
                                "{}/{}: {}",
                                skill.backend,
                                skill.name,
                                availability.label()
                            ))
                            .tooltip(move |window, cx| {
                                Tooltip::new(availability.detail()).build(window, cx)
                            }),
                    );
                }
                body = body.child(row);
            }
        }
        body.child(meta(
            "From each worker's last report. The check at launch still decides, and skips a \
             name the run's repository also defines.",
            cx,
        ))
    }

    /// Opens `agent`'s edit view and fills its fields.
    pub(crate) fn open_agent_edit(
        &mut self,
        space: &str,
        agent: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(fields) = self.state.open_agent_edit(space, agent) else {
            return;
        };
        self.load_agent_skills(space.into(), Some(agent.into()), cx);
        self.load_worker_skills(cx);
        self.load_space_skills(space.into(), cx);
        if self.state.models(space).is_none() {
            self.sync_models(space.into(), cx);
        }
        for (input, value) in [
            (&self.agent_edit_name, fields.name),
            (&self.agent_edit_role, fields.role),
        ] {
            input.update(cx, |input, cx| input.set_value(value, window, cx));
        }
        for (input, (_, value)) in self.agent_edit_models.iter().zip(fields.models) {
            input.update(cx, |input, cx| input.set_value(value, window, cx));
        }
        self.agent_edit_instructions.update(cx, |input, cx| {
            input.set_value(fields.instructions, window, cx);
        });
        self.agent_edit_name.focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    fn agent_fields(&self, cx: &App) -> AgentFields {
        let text = |input: &Entity<InputState>| input.read(cx).value().to_string();
        AgentFields {
            name: text(&self.agent_edit_name),
            role: text(&self.agent_edit_role),
            instructions: self.agent_edit_instructions.read(cx).value().to_string(),
            models: BackendKind::ALL
                .iter()
                .copied()
                .zip(self.agent_edit_models.iter().map(text))
                .collect(),
        }
    }

    /// Sends what changed in the edit view to the hub.
    fn save_agent(&mut self, cx: &mut Context<Self>) {
        if self
            .state
            .agent_edit()
            .is_some_and(|edit| self.state.agent_saving(edit))
        {
            return;
        }
        let submitted = self.agent_fields(cx);
        let request = match self.state.agent_update(&submitted) {
            Err(why) => {
                self.state.agent_save_validation(why.clone());
                self.state.report(Activity::Failed(why));
                cx.notify();
                return;
            }
            Ok(None) => {
                self.state.close_agent_edit();
                cx.notify();
                return;
            }
            Ok(Some(request)) => request,
        };
        let Some(edit) = self.state.begin_agent_save() else {
            return;
        };
        let core = Arc::clone(&self.core);
        self.state
            .report(Activity::Working(format!("Saving {}…", edit.agent)));
        self.run(
            async move {
                let saved = core
                    .read()
                    .await
                    .update_agent(Some(&edit.space), request)
                    .await;
                (edit, saved)
            },
            move |this, (edit, saved), cx| match saved {
                Ok(agent) => {
                    let name = agent.name.clone();
                    let current = this.agent_fields(cx);
                    let more = this
                        .state
                        .finish_agent_save(&edit, submitted, &current, agent);
                    this.state.report(Activity::Done(if more {
                        format!("Saved {name}. Newer edits still need to be saved.")
                    } else {
                        format!("Saved {name}. It applies from its next run.")
                    }));
                    this.refresh(cx);
                }
                Err(error) => {
                    let why = describe(&error);
                    this.state.fail_agent_save(&edit, why.clone());
                    this.state.report(Activity::Failed(why));
                }
            },
            cx,
        );
        cx.notify();
    }

    /// Asks for the agent's exact name before deleting it.
    fn confirm_agent_deletion(
        &mut self,
        space: String,
        agent: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if window.has_active_dialog(cx) || !self.state.offers_agent_delete(&space, &agent) {
            return;
        }
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Exact agent name"));
        let focus = input.focus_handle(cx);
        cx.observe_in(&input, window, |_, _, window, _| window.refresh())
            .detach();
        let view = cx.entity().downgrade();
        window.open_dialog(cx, move |dialog, _, cx| {
            let typed = input.read(cx).value();
            let enabled = typed.as_str() == agent;
            let (view, space, agent) = (view.clone(), space.clone(), agent.clone());
            let confirmation = input.clone();
            dialog
                .title(format!("Delete {agent}?"))
                .overlay_closable(false)
                .child(
                    v_flex()
                        .gap(MD)
                        .child(format!(
                            "This removes {agent}, its bindings and its standing rules from \
                             {space}. Its finished tasks keep its name."
                        ))
                        .child(meta(format!("Type {agent:?} to confirm."), cx))
                        .child(field(&input)),
                )
                .footer(
                    h_flex()
                        .justify_end()
                        .gap(SM)
                        .child(
                            button("cancel-agent-deletion")
                                .label("Cancel")
                                .on_click(|_, window, cx| window.close_dialog(cx)),
                        )
                        .child(
                            button("confirm-agent-deletion")
                                .danger()
                                .label("Delete agent")
                                .disabled(!enabled)
                                .on_click(move |event, window, cx| {
                                    if !enabled
                                        || matches!(event, ClickEvent::Keyboard(key) if matches!(key.button, KeyboardButton::Enter))
                                    {
                                        return;
                                    }
                                    let typed = confirmation.read(cx).value();
                                    if typed.as_str() != agent {
                                        return;
                                    }
                                    window.close_dialog(cx);
                                    let _gone = view.update(cx, |this, cx| {
                                        this.delete_agent(space.clone(), agent.clone(), cx);
                                    });
                                }),
                        ),
                )
        });
        window.on_next_frame(move |window, cx| focus.focus(window, cx));
    }

    fn delete_agent(&mut self, space: String, agent: String, cx: &mut Context<Self>) {
        let core = Arc::clone(&self.core);
        self.state
            .report(Activity::Working(format!("Deleting {agent}…")));
        self.run(
            async move {
                let result = core
                    .read()
                    .await
                    .delete_agent(Some(&space), &agent, &agent)
                    .await;
                (space, result)
            },
            |this, (space, result), cx| {
                match result {
                    Ok(agent) => this.state.agent_deleted(&space, &agent),
                    Err(error) => this.state.report(Activity::Failed(describe(&error))),
                }
                this.refresh(cx);
            },
            cx,
        );
        cx.notify();
    }

    /// The open edit view, with the agent's bindings beside it.
    pub(super) fn agent_edit_view(&self, edit: &AgentEdit, cx: &mut Context<Self>) -> Div {
        let muted = cx.theme().muted_foreground;
        let label = |text: &'static str| div().text_size(TYPE_BODY).text_color(muted).child(text);
        let backends = backend_picker(
            self,
            &edit.space,
            "agent-edit-backends",
            edit.backends,
            edit.saved_backend_label(),
            &edit.model_backends(),
            &self.agent_edit_models,
            |this, index| {
                if let Some(edit) = this.state.agent_edit_mut() {
                    edit.backends = index;
                }
            },
            cx,
        );
        let preview = edit.preview;
        let mode = ButtonGroup::new("agent-edit-instructions-mode")
            .outline()
            .compact()
            .child(button("agent-edit-write").label("Write").selected(!preview))
            .child(
                button("agent-edit-preview")
                    .label("Preview")
                    .selected(preview),
            )
            .on_click(cx.listener(|this, clicked: &Vec<usize>, _, cx| {
                if let Some(edit) = this.state.agent_edit_mut() {
                    edit.preview = clicked.first() == Some(&1);
                    cx.notify();
                }
            }));
        let instructions = if preview {
            let text = self.agent_edit_instructions.read(cx).value().to_string();
            div()
                .p(SM)
                .min_h_24()
                .text_size(TYPE_BODY)
                .bg(cx.theme().muted)
                .rounded(ROW_RADIUS)
                .whitespace_normal()
                .child(self.prose(
                    format!("agent-edit-preview-{}-{}", edit.space, edit.agent),
                    &edit.space,
                    None,
                    text,
                    cx,
                ))
                .into_any_element()
        } else {
            Textarea::new(&self.agent_edit_instructions)
                .rounded(FIELD_RADIUS)
                .aria_label("Agent instructions")
                .into_any_element()
        };

        let saving = self.state.agent_saving(edit);
        let actions = h_flex()
            .gap(SM)
            .flex_wrap()
            .child(
                button("agent-edit-save")
                    .small()
                    .primary()
                    .icon(AppIcon::Check)
                    .label(if saving { "Saving…" } else { "Save" })
                    .disabled(saving)
                    .on_click(cx.listener(|this, _, _, cx| this.save_agent(cx))),
            )
            .child(
                button("agent-edit-cancel")
                    .small()
                    .ghost()
                    .icon(AppIcon::X)
                    .label("Cancel")
                    .disabled(saving)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.close_agent_edit();
                        cx.notify();
                    })),
            );
        let delete =
            (!saving && self.state.offers_agent_delete(&edit.space, &edit.agent)).then(|| {
                let (space, agent) = (edit.space.clone(), edit.agent.clone());
                button("agent-edit-delete")
                    .small()
                    .ghost()
                    .icon(AppIcon::Trash)
                    .label("Delete agent…")
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.confirm_agent_deletion(space.clone(), agent.clone(), window, cx);
                    }))
            });
        let editor = card(cx)
            .w_full()
            .flex_none()
            .max_w(FORM_WIDTH)
            .child(
                h_flex()
                    .gap(MD)
                    .flex_wrap()
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_32()
                            .gap(XS)
                            .child(label("Name"))
                            .child(field(&self.agent_edit_name)),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_32()
                            .gap(XS)
                            .child(label("Role"))
                            .child(field(&self.agent_edit_role)),
                    ),
            )
            .child(backends)
            .child(self.playbook_picker(&edit.space, true, cx))
            .child(self.skill_picker(true, cx))
            .child(self.skill_availability(edit, cx))
            .child(
                h_flex()
                    .justify_between()
                    .items_center()
                    .child(label("Instructions (Markdown)"))
                    .child(mode),
            )
            .child(instructions)
            .children(edit.save_error().map(|error| {
                meta(format!("Could not save agent: {error}"), cx)
                    .text_color(Status::Failed.text(cx.theme()))
            }))
            .child(meta("Changes apply from the next run.", cx));

        let mut bound = v_flex().gap(SM).child(section("Project assignments"));
        let bindings = self.state.agent_bindings(&edit.space, &edit.agent);
        if bindings.is_empty() {
            bound = bound.child(meta("Add this agent from a project’s Team tab.", cx));
        }
        for row in bindings {
            let lead = if row.binding.is_lead { " · lead" } else { "" };
            let ceiling = self.state.project_ceiling(&edit.space, &row.project);
            let mode = format!("{}{lead}", mode_name(row.binding.effective_mode(ceiling)));
            let (space, project) = (edit.space.clone(), row.project);
            bound = bound.child(
                h_flex()
                    .gap(XS)
                    .justify_between()
                    .flex_wrap()
                    .child(
                        button(SharedString::from(format!("agent-edit-binding-{project}")))
                            .small()
                            .ghost()
                            .label(project.clone())
                            .icon(AppIcon::ChevronRight)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.go(
                                    Screen::Project {
                                        space: space.clone(),
                                        project: project.clone(),
                                        tab: Tab::Team,
                                    },
                                    cx,
                                );
                            })),
                    )
                    .child(meta(mode, cx)),
            );
        }
        v_flex()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .gap(LG)
            .child(page_header(
                format!("Edit {}", edit.agent),
                Some(meta(format!("{} / Team", edit.space), cx)),
                Some(actions),
            ))
            .child(
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .overflow_y_scrollbar()
                    .id("agent-editor")
                    .child(
                        h_flex()
                            .w_full()
                            .pr(SCROLLBAR_GUTTER)
                            .pb_4()
                            .gap(MD)
                            .items_start()
                            .flex_wrap()
                            .child(editor)
                            .child(
                                v_flex()
                                    .w_56()
                                    .max_w_full()
                                    .gap(LG)
                                    .child(bound)
                                    .children(delete.map(|button| h_flex().child(button))),
                            ),
                    ),
            )
    }
}
