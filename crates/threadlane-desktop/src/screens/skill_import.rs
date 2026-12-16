//! The "Import from GitHub" pane of `Team → Skills` (#884): a link, the
//! review of what it holds, a worker, and an explicit install. Above it,
//! what Threadlane imported on each worker, with Update and Remove (#907).

use std::sync::Arc;

use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _, h_flex, v_flex,
};
use gpui_kit::*;
use threadlane_core::ids::MachineId;
use threadlane_core::skill_import::{
    BundlePreview, ImportState, InstalledBundle, RolloutState, SkillResult, SkillUpdate,
};
use threadlane_desktop::{
    Activity, ImportBusy, PendingChange, SkillImportView, bound_warning, count_form, describe,
    import_worker_label, installed_line, license_line, short_commit, skill_outcome_line,
};

use crate::Desktop;
use crate::components::{button, field, meta, section};
use crate::icons::AppIcon;
use crate::tokens::{SCROLLBAR_GUTTER, SM, Status, TYPE_BODY, XS};

enum RolloutAction {
    Pin {
        review: String,
        expected: Option<String>,
    },
    Unpin(String),
    Sync {
        review: String,
        machine: MachineId,
        worker: String,
        expected: Option<InstalledBundle>,
        revision: String,
    },
}

impl Desktop {
    fn change_skill_rollout(
        &mut self,
        space: String,
        action: RolloutAction,
        cx: &mut Context<Self>,
    ) {
        let Some(token) = self.state.begin_skill_rollout(&space) else {
            return;
        };
        let core = Arc::clone(&self.core);
        self.run(
            async move {
                let client = core.read().await;
                let result = match action {
                    RolloutAction::Pin { review, expected } => client
                        .pin_skill_bundle(Some(&space), review, expected)
                        .await
                        .map(|()| (None, "Skill revision pinned for this space.".to_owned())),
                    RolloutAction::Unpin(review) => client
                        .unpin_skill_bundle(Some(&space), review)
                        .await
                        .map(|()| (None, "Pin removed. Worker files were not changed.".to_owned())),
                    RolloutAction::Sync {
                        review,
                        machine,
                        worker,
                        expected,
                        revision,
                    } => client
                        .sync_pinned_skill_bundle(Some(&space), review, machine, expected)
                        .await
                        .map(|skills| {
                            let note = if skills.is_empty() {
                                format!("{worker} already reports revision {revision}.")
                            } else if skills
                                .iter()
                                .any(|skill| matches!(skill.result, SkillResult::Kept { .. }))
                            {
                                format!("Some skills stayed unchanged while syncing {revision} on {worker}. Check the result.")
                            } else {
                                format!("{worker} applied reviewed revision {revision}.")
                            };
                            (Some((worker, skills)), note)
                        }),
                }
                .map_err(|error| describe(&error));
                (space, result)
            },
            move |this, (space, result), cx| {
                let (outcome, error, report) = match result {
                    Ok((outcome, note)) => (outcome, None, Activity::Done(note)),
                    Err(why) => (None, Some(why.clone()), Activity::Failed(why)),
                };
                let applied = this
                    .state
                    .finish_skill_rollout(&space, token, outcome, error);
                // Even a stale completion might have changed worker inventory.
                this.load_imported_skills(space, cx);
                if applied {
                    this.state.report(report);
                }
            },
            cx,
        );
        cx.notify();
    }

    fn skill_rollout_list<E: ParentElement>(
        &self,
        mut pane: E,
        space: &str,
        view: &SkillImportView,
        cx: &mut Context<Self>,
    ) -> E {
        let Some(imported) = &view.imported else {
            return pane;
        };
        if imported.rollouts.is_empty() {
            return pane;
        }
        let busy = view.busy.is_some() || view.listing || view.listing_error.is_some();
        pane = pane.child(section("Space skill rollout")).child(
            meta(
                "A pin selects one reviewed revision. Each worker changes only when you sync it. Changing a pin does not cancel a sync already queued.",
                cx,
            )
            .whitespace_normal(),
        );
        for rollout in &imported.rollouts {
            let pin = &rollout.pin;
            let id = &pin.review;
            let (unpin_space, unpin_review) = (space.to_owned(), id.clone());
            let mut rows = v_flex()
                .gap(XS)
                .child(
                    section(format!(
                        "{} · {}",
                        pin.name,
                        short_commit(&pin.source.commit)
                    ))
                    .child(
                        button(SharedString::from(format!("skill-unpin-{id}")))
                            .small()
                            .ghost()
                            .label("Unpin")
                            .disabled(busy)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.change_skill_rollout(
                                    unpin_space.clone(),
                                    RolloutAction::Unpin(unpin_review.clone()),
                                    cx,
                                );
                            })),
                    ),
                )
                .child(
                    meta(
                        format!("{} / {}", pin.source.repository, pin.source.path),
                        cx,
                    )
                    .whitespace_normal(),
                );
            for worker in &rollout.workers {
                let status = match &worker.state {
                    RolloutState::Current if worker.listed_by.is_empty() => {
                        "Pinned revision installed; provider readiness unconfirmed".to_owned()
                    }
                    RolloutState::Current => {
                        let names: Vec<_> =
                            worker.listed_by.iter().map(|kind| kind.as_str()).collect();
                        format!("Pinned revision installed · listed by {}", names.join(", "))
                    }
                    RolloutState::Missing => "Not installed".to_owned(),
                    RolloutState::Behind { commit } => {
                        format!("Different revision · {}", short_commit(commit))
                    }
                    RolloutState::Incomplete => "Pinned revision partially installed".to_owned(),
                    RolloutState::Conflicting => {
                        "Conflicting imports; inspect installed skills below".to_owned()
                    }
                    RolloutState::Offline => "Offline".to_owned(),
                    RolloutState::Outdated => "Update Threadlane on this worker".to_owned(),
                    RolloutState::Unknown => {
                        "Inventory unavailable; refresh or check the worker logs".to_owned()
                    }
                };
                let mut line = h_flex()
                    .gap(SM)
                    .flex_wrap()
                    .items_center()
                    .child(meta(format!("{}: {status}", worker.name), cx).whitespace_normal());
                if matches!(
                    worker.state,
                    RolloutState::Missing | RolloutState::Behind { .. } | RolloutState::Incomplete
                ) {
                    let sync_space = space.to_owned();
                    let review = id.clone();
                    let name = worker.name.clone();
                    let machine = worker.machine;
                    let expected = worker.expected.clone();
                    let revision = short_commit(&pin.source.commit);
                    line = line.child(
                        button(SharedString::from(format!("skill-sync-{id}-{machine}")))
                            .small()
                            .outline()
                            .label(if matches!(worker.state, RolloutState::Behind { .. }) {
                                "Replace with pin"
                            } else {
                                "Sync pin"
                            })
                            .accessibility_label(format!("Sync pinned {} on {name}", pin.name))
                            .disabled(busy)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.change_skill_rollout(
                                    sync_space.clone(),
                                    RolloutAction::Sync {
                                        review: review.clone(),
                                        machine,
                                        worker: name.clone(),
                                        expected: expected.clone(),
                                        revision: revision.clone(),
                                    },
                                    cx,
                                );
                            })),
                    );
                }
                rows = rows.child(line);
                if matches!(worker.state, RolloutState::Behind { .. }) {
                    let dropped: Vec<_> = worker
                        .expected
                        .iter()
                        .flat_map(|bundle| &bundle.skills)
                        .filter(|name| !pin.skills.contains(name))
                        .map(String::as_str)
                        .collect();
                    if !dropped.is_empty() {
                        rows = rows.child(
                            meta(
                                format!(
                                    "Replacing this revision removes {} on this worker.",
                                    dropped.join(", ")
                                ),
                                cx,
                            )
                            .whitespace_normal()
                            .text_color(Status::Waiting.text(cx.theme())),
                        );
                    }
                }
            }
            pane = pane.child(rows);
        }
        pane
    }

    fn preview_skill_bundle(&mut self, space: String, cx: &mut Context<Self>) {
        let source = self.skill_source.read(cx).value().trim().to_owned();
        if source.is_empty() {
            return;
        }
        let Some(token) = self.state.begin_bundle_preview(&space) else {
            return;
        };
        let core = Arc::clone(&self.core);
        self.run(
            async move {
                let result = core
                    .read()
                    .await
                    .preview_skill_bundle(Some(&space), &source)
                    .await
                    .map_err(|error| describe(&error));
                (space, result)
            },
            move |this, (space, result), _| {
                this.state.apply_bundle_preview(&space, token, result);
            },
            cx,
        );
        cx.notify();
    }

    fn install_skill_bundle(&mut self, space: String, cx: &mut Context<Self>) {
        let Some(request) = self.state.begin_bundle_install(&space) else {
            return;
        };
        self.state.report(Activity::Working(format!(
            "Installing {} on {}…",
            request.bundle, request.worker
        )));
        let core = Arc::clone(&self.core);
        self.run(
            async move {
                let result = core
                    .read()
                    .await
                    .install_skill_bundle(Some(&space), &request.review, request.machine)
                    .await
                    .map_err(|error| describe(&error));
                (space, request, result)
            },
            |this, (space, request, result), cx| {
                let note = this.state.apply_bundle_install(&space, &request, result);
                if note.is_ok() {
                    this.load_imported_skills(space, cx);
                }
                this.state.report(match note {
                    Ok(note) => Activity::Done(note),
                    Err(why) => Activity::Failed(why),
                });
            },
            cx,
        );
        cx.notify();
    }

    /// Reads what Threadlane imported on the space's workers (#907).
    pub(super) fn load_imported_skills(&mut self, space: String, cx: &mut Context<Self>) {
        let Some(pane) = self.state.begin_imported_listing(&space) else {
            return;
        };
        let core = Arc::clone(&self.core);
        self.run(
            async move {
                let result = core
                    .read()
                    .await
                    .imported_skills(Some(&space))
                    .await
                    .map_err(|error| describe(&error));
                (space, result)
            },
            move |this, (space, result), cx| {
                if this.state.apply_imported_listing(&space, pane, result) {
                    this.load_imported_skills(space, cx);
                }
            },
            cx,
        );
        cx.notify();
    }

    fn review_skill_update(
        &mut self,
        space: String,
        machine: MachineId,
        name: &str,
        commit: &str,
        cx: &mut Context<Self>,
    ) {
        let Some(request) = self
            .state
            .begin_update_review(&space, machine, name, commit)
        else {
            return;
        };
        let core = Arc::clone(&self.core);
        self.run(
            async move {
                let result = core
                    .read()
                    .await
                    .preview_skill_update(
                        Some(&space),
                        request.machine,
                        &request.name,
                        &request.commit,
                    )
                    .await
                    .map_err(|error| describe(&error));
                (space, request.token, result)
            },
            |this, (space, token, result), _| {
                this.state.apply_update_review(&space, token, result);
            },
            cx,
        );
        cx.notify();
    }

    /// Applies the update or removal the pane shows.
    fn apply_import_change(&mut self, space: String, cx: &mut Context<Self>) {
        let Some(request) = self.state.begin_import_change(&space) else {
            return;
        };
        self.state.report(Activity::Working(match request.review {
            Some(_) => format!("Updating {} on {}…", request.name, request.worker),
            None => format!("Removing {} from {}…", request.name, request.worker),
        }));
        let core = Arc::clone(&self.core);
        self.run(
            async move {
                let client = core.read().await;
                let result = match &request.review {
                    Some(review) => {
                        client
                            .update_skill_bundle(
                                Some(&space),
                                review,
                                request.machine,
                                &request.name,
                                &request.commit,
                            )
                            .await
                    }
                    None => {
                        client
                            .remove_skill_bundle(
                                Some(&space),
                                request.machine,
                                &request.name,
                                &request.commit,
                            )
                            .await
                    }
                }
                .map_err(|error| describe(&error));
                (space, request, result)
            },
            |this, (space, request, result), cx| {
                let note = this.state.apply_import_change(&space, &request, result);
                // Either way the worker may have changed; list it again.
                this.load_imported_skills(space, cx);
                this.state.report(match note {
                    Ok(note) => Activity::Done(note),
                    Err(why) => Activity::Failed(why),
                });
            },
            cx,
        );
        cx.notify();
    }

    /// What Threadlane imported on each worker, with Update and Remove.
    fn imported_list<E: ParentElement>(
        &self,
        mut pane: E,
        space: &str,
        view: &SkillImportView,
        cx: &mut Context<Self>,
    ) -> E {
        let busy = view.busy.is_some();
        let refresh = space.to_owned();
        pane = pane.child(
            section("Installed by Threadlane").child(
                button("skill-imports-refresh")
                    .small()
                    .ghost()
                    .label(if view.listing {
                        "Reading…"
                    } else {
                        "Refresh"
                    })
                    .disabled(view.listing)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.load_imported_skills(refresh.clone(), cx);
                    })),
            ),
        );
        if let Some(why) = &view.listing_error {
            pane = pane.child(
                meta(format!("Could not list imported skills: {why}"), cx)
                    .whitespace_normal()
                    .text_color(Status::Failed.text(cx.theme())),
            );
        }
        let workers = view.imports();
        if view.imported.is_some() && workers.is_empty() {
            pane = pane.child(
                meta(
                    "No worker of this space lists a skill imported from GitHub. Skills from a provider's own folders are not shown here and are never changed.",
                    cx,
                )
                .whitespace_normal(),
            );
        }
        let bound = view
            .imported
            .as_ref()
            .map(|imported| imported.bound.as_slice())
            .unwrap_or_default();
        for worker in workers {
            let state = match worker.state {
                ImportState::Ready => None,
                ImportState::Offline => Some("offline; shows what it last reported"),
                ImportState::Outdated => Some("needs an update to change its imports"),
            };
            for bundle in &worker.bundles {
                let id = format!(
                    "{}-{}-{}",
                    worker.machine,
                    bundle.name,
                    short_commit(&bundle.source.commit)
                );
                let (update, remove) = (space.to_owned(), space.to_owned());
                let (machine, name, commit) = (
                    worker.machine,
                    bundle.name.clone(),
                    bundle.source.commit.clone(),
                );
                let (remove_name, remove_commit) = (name.clone(), commit.clone());
                let mut row = v_flex()
                    .gap(XS)
                    .child(
                        div()
                            .text_size(TYPE_BODY)
                            .font_weight(FontWeight::MEDIUM)
                            .child(format!("{} on {}", bundle.name, worker.name)),
                    )
                    .child(meta(installed_line(bundle), cx).whitespace_normal());
                let agents = threadlane_core::skill_import::bound_to(bound, &bundle.skills);
                if !agents.is_empty() {
                    let names: Vec<String> = agents
                        .iter()
                        .map(|(agent, skills)| format!("{agent} ({})", skills.join(", ")))
                        .collect();
                    row = row.child(
                        meta(format!("Bound to {}", names.join(", ")), cx).whitespace_normal(),
                    );
                }
                if let Some(state) = state {
                    row = row.child(
                        meta(format!("{}: {state}", worker.name), cx)
                            .whitespace_normal()
                            .text_color(Status::Waiting.text(cx.theme())),
                    );
                }
                let ready = worker.state == ImportState::Ready;
                row = row.child(
                    h_flex()
                        .gap(XS)
                        .child(
                            button(SharedString::from(format!("skill-import-update-{id}")))
                                .small()
                                .outline()
                                .label("Update…")
                                .disabled(busy || !ready)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.review_skill_update(
                                        update.clone(),
                                        machine,
                                        &name,
                                        &commit,
                                        cx,
                                    );
                                })),
                        )
                        .child(
                            button(SharedString::from(format!("skill-import-remove-{id}")))
                                .small()
                                .ghost()
                                .label("Remove…")
                                .disabled(busy || !ready)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.state.ask_import_removal(
                                        &remove,
                                        machine,
                                        &remove_name,
                                        &remove_commit,
                                    );
                                    cx.notify();
                                })),
                        ),
                );
                pane = pane.child(row);
            }
        }
        if let Some(change) = &view.change {
            pane = self.pending_change(pane, space, view, change, cx);
        }
        pane
    }

    /// The update's two commits and review, or the removal to confirm,
    /// with the agents bound to what changes.
    fn pending_change<E: ParentElement>(
        &self,
        mut pane: E,
        space: &str,
        view: &SkillImportView,
        change: &PendingChange,
        cx: &mut Context<Self>,
    ) -> E {
        let busy = view.busy.is_some();
        let (apply, cancel) = (space.to_owned(), space.to_owned());
        let warning = bound_warning(
            &change.bound(),
            matches!(change, PendingChange::Remove { .. }),
        );
        let label = match (change, view.busy) {
            (_, Some(ImportBusy::Updating)) => "Updating…".to_owned(),
            (_, Some(ImportBusy::Removing)) => "Removing…".to_owned(),
            (PendingChange::Update(update), _) => format!("Update on {}", update.worker),
            (PendingChange::Remove { worker, .. }, _) => format!("Remove from {worker}"),
        };
        let mut can_apply = !busy && !view.change_blocked();
        match change {
            PendingChange::Update(update) => {
                can_apply &= !update.is_current();
                pane = self.update_commits(pane, update, cx);
            }
            PendingChange::Remove { worker, bundle, .. } => {
                pane = pane.child(section(format!("Remove {} from {worker}?", bundle.name))).child(
                    meta(
                        format!(
                            "Deletes {} from {worker}'s imported skills for this space only. Other workers, other spaces and provider skills stay as they are.",
                            bundle.skills.join(", ")
                        ),
                        cx,
                    )
                    .whitespace_normal(),
                );
            }
        }
        if let Some(warning) = warning {
            pane = pane.child(
                meta(warning, cx)
                    .whitespace_normal()
                    .text_color(Status::Waiting.text(cx.theme())),
            );
        }
        let confirm = button("skill-import-apply-change").label(label);
        let confirm = if matches!(change, PendingChange::Remove { .. }) {
            confirm.danger()
        } else {
            confirm.primary()
        };
        pane =
            pane.child(
                h_flex()
                    .gap(XS)
                    .child(confirm.disabled(!can_apply).on_click(cx.listener(
                        move |this, _, _, cx| {
                            this.apply_import_change(apply.clone(), cx);
                        },
                    )))
                    .child(
                        button("skill-import-cancel-change")
                            .ghost()
                            .label("Cancel")
                            .disabled(busy)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.state.cancel_import_change(&cancel);
                                cx.notify();
                            })),
                    ),
            );
        if let PendingChange::Update(update) = change {
            pane = self.bundle_review(pane, &update.preview, cx);
        }
        pane
    }

    /// Both pinned commits of an update, and what it removes.
    fn update_commits<E: ParentElement>(
        &self,
        mut pane: E,
        update: &SkillUpdate,
        cx: &mut Context<Self>,
    ) -> E {
        let mono = cx.theme().mono_font_family.clone();
        pane = pane
            .child(section(format!(
                "Update {} on {}",
                update.installed.name, update.worker
            )))
            .child(
                h_flex().gap(XS).child(meta("Installed", cx)).child(
                    self.copyable(
                        "skill-update-installed",
                        update.installed.source.commit.clone(),
                        cx,
                    )
                    .font_family(mono.clone()),
                ),
            )
            .child(
                h_flex().gap(XS).child(meta("Reviewed", cx)).child(
                    self.copyable(
                        "skill-update-reviewed",
                        update.preview.source.commit.clone(),
                        cx,
                    )
                    .font_family(mono),
                ),
            );
        if update.is_current() {
            pane = pane.child(
                meta(
                    "The installed commit is the latest; there is nothing to update.",
                    cx,
                )
                .whitespace_normal(),
            );
        } else {
            pane = pane.child(
                meta(
                    "Exactly the reviewed commit is installed. If any step fails, the installed one stays as it is.",
                    cx,
                )
                .whitespace_normal(),
            );
        }
        let dropped = update.dropped();
        if !dropped.is_empty() {
            pane = pane.child(
                meta(
                    format!(
                        "The newer revision no longer has {}; updating removes {}.",
                        dropped.join(", "),
                        if dropped.len() == 1 { "it" } else { "them" }
                    ),
                    cx,
                )
                .whitespace_normal()
                .text_color(Status::Waiting.text(cx.theme())),
            );
        }
        pane
    }

    pub(super) fn skill_import_pane(
        &self,
        space: &str,
        view: &SkillImportView,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let busy = view.busy.is_some();
        let (close, read) = (space.to_owned(), space.to_owned());
        let mut pane = v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scrollbar()
            .id("skill-import")
            .gap(SM)
            .pr(SCROLLBAR_GUTTER)
            .child(
                section("Import from GitHub").child(
                    button("skill-import-close")
                        .small()
                        .ghost()
                        .icon(AppIcon::X)
                        .label("Close")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.state.close_skill_import(&close);
                            cx.notify();
                        })),
                ),
            )
            .child(
                meta(
                    "Link to the folder of an Agent Plugins 1.0 bundle, the one that holds plugin.json. You review it before anything is installed.",
                    cx,
                )
                .whitespace_normal(),
            )
            .child(
                h_flex()
                    .gap(SM)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(field(&self.skill_source).aria_label("GitHub link")),
                    )
                    .child(
                        button("skill-import-preview")
                            .outline()
                            .label(if view.busy == Some(ImportBusy::Reading) {
                                "Reading…"
                            } else {
                                "Preview"
                            })
                            .disabled(busy)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.preview_skill_bundle(read.clone(), cx);
                            })),
                    ),
            );
        pane = self.skill_rollout_list(pane, space, view, cx);
        pane = self.imported_list(pane, space, view, cx);
        if let Some(preview) = &view.preview {
            pane = self.bundle_review(pane, preview, cx);
            pane = self.bundle_install(pane, space, view, preview, cx);
        }
        if let Some(why) = &view.error {
            pane = pane.child(
                meta(why.clone(), cx)
                    .whitespace_normal()
                    .text_color(Status::Failed.text(cx.theme())),
            );
        }
        if let Some((worker, skills)) = &view.outcome {
            pane = pane.child(section(format!("Result on {worker}")));
            for outcome in skills {
                let (line, problem) = skill_outcome_line(outcome);
                let line = meta(line, cx).whitespace_normal();
                pane = pane.child(if problem {
                    line.text_color(Status::Waiting.text(cx.theme()))
                } else {
                    line
                });
            }
            let usable = skills.iter().any(|skill| {
                !matches!(
                    skill.result,
                    SkillResult::Removed | SkillResult::Kept { .. }
                )
            });
            if usable {
                pane = pane.child(
                    meta(
                        "To use one, open an agent and pick it under its provider's skills.",
                        cx,
                    )
                    .whitespace_normal(),
                );
            }
        }
        pane.into_any_element()
    }

    /// The source, commit, license, skills and what is left out.
    fn bundle_review<E: ParentElement>(
        &self,
        mut pane: E,
        preview: &BundlePreview,
        cx: &mut Context<Self>,
    ) -> E {
        let url = preview.source.url();
        let mut title = preview.name.clone();
        if let Some(version) = &preview.version {
            title = format!("{title} {version}");
        }
        let place = if preview.source.path.is_empty() {
            preview.source.repository.clone()
        } else {
            format!("{}/{}", preview.source.repository, preview.source.path)
        };
        let mut facts = vec![format!("Source: {place}")];
        if let Some(author) = &preview.author {
            facts.push(format!("Author: {author}"));
        }
        facts.push(format!("License: {}", license_line(preview)));
        pane = pane
            .child(
                section(title).child(
                    button("skill-import-open")
                        .small()
                        .ghost()
                        .icon(AppIcon::ExternalLink)
                        .label("Open this commit")
                        .on_click(move |_, _, cx| cx.open_url(&url)),
                ),
            )
            .children(
                preview
                    .description
                    .clone()
                    .map(|text| div().text_size(TYPE_BODY).whitespace_normal().child(text)),
            )
            .children(
                facts
                    .into_iter()
                    .map(|fact| meta(fact, cx).whitespace_normal()),
            )
            .child(
                h_flex().gap(XS).child(meta("Commit", cx)).child(
                    self.copyable("skill-import-commit", preview.source.commit.clone(), cx)
                        .font_family(cx.theme().mono_font_family.clone()),
                ),
            )
            .child(section(format!(
                "{} {} to install",
                preview.skills.len(),
                count_form(preview.skills.len(), "skill", "skills")
            )));
        for skill in &preview.skills {
            let files: Vec<String> = skill
                .files
                .iter()
                .map(|file| {
                    let run = if file.executable { ", executable" } else { "" };
                    format!("{} ({} bytes{run})", file.path, file.bytes)
                })
                .collect();
            pane = pane.child(
                v_flex()
                    .gap(XS)
                    .child(
                        div()
                            .text_size(TYPE_BODY)
                            .font_weight(FontWeight::MEDIUM)
                            .child(skill.name.clone()),
                    )
                    .child(meta(skill.description.clone(), cx).whitespace_normal())
                    .child(
                        meta(files.join(" · "), cx)
                            .whitespace_normal()
                            .font_family(cx.theme().mono_font_family.clone()),
                    ),
            );
        }
        if !preview.left_out.is_empty() {
            pane = pane.child(section("Not supported, not turned on"));
            for left in &preview.left_out {
                pane = pane
                    .child(meta(format!("{}: {}", left.item, left.reason), cx).whitespace_normal());
            }
        }
        pane
    }

    /// The worker picker and the install button.
    fn bundle_install<E: ParentElement>(
        &self,
        pane: E,
        space: &str,
        view: &SkillImportView,
        preview: &BundlePreview,
        cx: &mut Context<Self>,
    ) -> E {
        let busy = view.busy.is_some();
        let mut workers = h_flex().gap(XS).flex_wrap();
        for worker in &preview.workers {
            let (pick, machine) = (space.to_owned(), worker.machine);
            workers = workers.child(
                button(SharedString::from(format!("skill-import-worker-{machine}")))
                    .small()
                    .outline()
                    .label(import_worker_label(worker))
                    .selected(view.worker == Some(machine))
                    .disabled(busy || worker.state != ImportState::Ready)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.state.pick_import_worker(&pick, machine);
                        cx.notify();
                    })),
            );
        }
        let install = space.to_owned();
        let label = match (view.busy, view.ready_worker()) {
            (Some(ImportBusy::Installing), _) => "Installing…".to_owned(),
            (_, Some(worker)) => format!("Install on {}", worker.name),
            (_, None) => "Pick a worker to install".to_owned(),
        };
        let expected = view.imported.as_ref().and_then(|imported| {
            imported
                .rollouts
                .iter()
                .find(|rollout| {
                    rollout
                        .pin
                        .source
                        .repository
                        .eq_ignore_ascii_case(&preview.source.repository)
                        && rollout.pin.source.path == preview.source.path
                })
                .map(|rollout| rollout.pin.review.clone())
        });
        let pin_current = expected.as_ref() == Some(&preview.review);
        let pin_label = if pin_current {
            "Pinned for this space"
        } else if expected.is_some() {
            "Replace space pin"
        } else {
            "Pin for this space"
        };
        let pin_space = space.to_owned();
        let review = preview.review.clone();
        pane.child(section("Worker"))
            .child(
                meta(
                    format!("Only {space}'s tasks on the worker you pick get these skills. Existing skills are kept, and nothing in the bundle is run."),
                    cx,
                )
                .whitespace_normal(),
            )
            .child(workers)
            .child(
                h_flex().child(
                    button("skill-import-install")
                        .primary()
                        .label(label)
                        .disabled(busy || view.ready_worker().is_none())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.install_skill_bundle(install.clone(), cx);
                        })),
                )
                .gap(XS).flex_wrap()
                .child(button("space-skill-pin")
                    .outline().label(pin_label)
                    .disabled(busy || pin_current || view.listing || view.imported.is_none() || view.listing_error.is_some())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.change_skill_rollout(pin_space.clone(), RolloutAction::Pin {
                            review: review.clone(), expected: expected.clone(),
                        }, cx);
                    }))),
            )
    }
}
