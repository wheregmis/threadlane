//! The "Import from GitHub" pane of `Team → Skills` (#884): a link, the
//! review of what it holds, a worker, and an explicit install.

use std::sync::Arc;

use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _, h_flex, v_flex,
};
use gpui_kit::*;
use threadlane_core::skill_import::{BundlePreview, ImportState};
use threadlane_desktop::{
    Activity, ImportBusy, SkillImportView, count_form, describe, import_worker_label, license_line,
    skill_outcome_line,
};

use crate::Desktop;
use crate::components::{button, field, meta, section};
use crate::icons::AppIcon;
use crate::tokens::{SCROLLBAR_GUTTER, SM, Status, TYPE_BODY, XS};

impl Desktop {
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
            |this, (space, request, result), _| {
                let note = this.state.apply_bundle_install(&space, &request, result);
                this.state.report(match note {
                    Ok(note) => Activity::Done(note),
                    Err(why) => Activity::Failed(why),
                });
            },
            cx,
        );
        cx.notify();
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
            pane = pane.child(
                meta(
                    "To use one, open an agent and pick it under its provider's skills.",
                    cx,
                )
                .whitespace_normal(),
            );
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
                ),
            )
    }
}
