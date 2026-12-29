//! A project's reference links (#886): the row under its header, and the
//! list in Setup that adds, changes and removes them. Links open in the
//! browser when clicked; nothing here fetches them.

use std::sync::Arc;

use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::{Disableable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::*;
use threadlane_core::reference::{MAX_REFERENCE_LINKS, ReferenceLink};
use threadlane_desktop::{Activity, EmptyRegion, describe, edited_references};

use super::empty;
use crate::Desktop;
use crate::components::{button, count, field, meta, section};
use crate::icons::AppIcon;
use crate::tokens::{SM, XS};

/// The open reference link form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReferenceForm {
    pub(crate) space: String,
    pub(crate) project: String,
    /// The link being changed; `None` adds one.
    pub(crate) original: Option<ReferenceLink>,
}

impl Desktop {
    /// The project's links under its header; nothing when it has none.
    pub(super) fn reference_row(&self, space: &str, project: &str, cx: &App) -> Option<Div> {
        let links = self.state.reference_links(space, project);
        (!links.is_empty()).then(|| {
            h_flex()
                .gap(SM)
                .flex_wrap()
                .child(meta("References", cx))
                .children(links.iter().enumerate().map(|(index, link)| {
                    let url = link.url.clone();
                    button(SharedString::from(format!("reference-{index}")))
                        .small()
                        .link()
                        .icon(AppIcon::ExternalLink)
                        .label(link.name.clone())
                        .accessibility_label(format!("Open {} in the browser", link.name))
                        .tooltip(link.url.clone())
                        .on_click(move |_, _, cx| cx.open_url(&url))
                }))
        })
    }

    /// The links in Setup, each with its address, Edit and Remove.
    pub(super) fn reference_settings(
        &self,
        space: &str,
        project: &str,
        cx: &mut Context<Self>,
    ) -> Div {
        let links = self.state.reference_links(space, project);
        let fixed = self.state.is_archived(space, project) || self.reference_saving;
        let mut list = v_flex()
            .gap(SM)
            .child(section("Reference links").children(count(links.len(), cx)))
            .child(meta(
                "Offered as optional references to tasks that start from now on. Threadlane \
                 never opens them. Don’t add links that contain passwords or access tokens.",
                cx,
            ));
        if links.is_empty() {
            list = list.child(empty(EmptyRegion::References, cx));
        }
        for (index, link) in links.iter().enumerate() {
            let url = link.url.clone();
            let form = ReferenceForm {
                space: space.to_owned(),
                project: project.to_owned(),
                original: Some(link.clone()),
            };
            let (removed, done) = (form.clone(), format!("Removed {}", link.name));
            let rest: Vec<_> = links
                .iter()
                .filter(|other| *other != link)
                .cloned()
                .collect();
            let current = links.to_vec();
            list = list.child(
                h_flex()
                    .gap(SM)
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(
                                button(SharedString::from(format!("setup-reference-{index}")))
                                    .small()
                                    .link()
                                    .self_start()
                                    .label(link.name.clone())
                                    .accessibility_label(format!(
                                        "Open {} in the browser",
                                        link.name
                                    ))
                                    .on_click(move |_, _, cx| cx.open_url(&url)),
                            )
                            .child(meta(link.url.clone(), cx).truncate()),
                    )
                    .child(
                        button(SharedString::from(format!("edit-reference-{index}")))
                            .small()
                            .ghost()
                            .flex_none()
                            .label("Edit")
                            .accessibility_label(format!("Edit reference link {}", link.name))
                            .disabled(fixed)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.open_reference_form(form.clone(), window, cx);
                            })),
                    )
                    .child(
                        button(SharedString::from(format!("remove-reference-{index}")))
                            .small()
                            .ghost()
                            .flex_none()
                            .label("Remove")
                            .accessibility_label(format!("Remove reference link {}", link.name))
                            .disabled(fixed)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.save_references(
                                    removed.clone(),
                                    current.clone(),
                                    rest.clone(),
                                    done.clone(),
                                    cx,
                                );
                            })),
                    ),
            );
        }
        if self.state.is_archived(space, project) {
            return list;
        }
        match self
            .reference_form
            .as_ref()
            .filter(|form| form.space == space && form.project == project)
        {
            Some(form) => list.child(self.reference_fields(form, cx)),
            None if links.len() >= MAX_REFERENCE_LINKS => list.child(meta(
                format!("A project can have at most {MAX_REFERENCE_LINKS} reference links."),
                cx,
            )),
            None => {
                let form = ReferenceForm {
                    space: space.to_owned(),
                    project: project.to_owned(),
                    original: None,
                };
                list.child(
                    button("add-reference")
                        .small()
                        .ghost()
                        .self_start()
                        .tab_stop(true)
                        .icon(AppIcon::ExternalLink)
                        .label("Add reference link")
                        .disabled(fixed)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.open_reference_form(form.clone(), window, cx);
                        })),
                )
            }
        }
    }

    fn reference_fields(&self, form: &ReferenceForm, cx: &mut Context<Self>) -> Div {
        let (save, save_label) = if form.original.is_some() {
            ("Save", "Save reference link")
        } else {
            ("Add", "Add reference link")
        };
        v_flex()
            .gap(SM)
            .children(
                [
                    ("Name", &self.reference_name),
                    ("HTTPS address", &self.reference_url),
                ]
                .into_iter()
                .map(|(title, input)| {
                    v_flex()
                        .gap(XS)
                        .child(meta(title, cx))
                        .child(field(input).disabled(self.reference_saving))
                }),
            )
            .child(
                h_flex()
                    .gap(SM)
                    .child(
                        button("reference-save")
                            .small()
                            .primary()
                            .label(save)
                            .accessibility_label(save_label)
                            .disabled(self.reference_saving)
                            .on_click(cx.listener(|this, _, _, cx| this.submit_reference(cx))),
                    )
                    .child(
                        button("reference-cancel")
                            .small()
                            .label("Cancel")
                            .disabled(self.reference_saving)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.reference_form = None;
                                cx.notify();
                            })),
                    ),
            )
    }

    /// Opens `form` with its fields filled from the link it changes.
    pub(crate) fn open_reference_form(
        &mut self,
        form: ReferenceForm,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (name, url) = form
            .original
            .clone()
            .map_or_else(Default::default, |link| (link.name, link.url));
        for (input, value) in [(&self.reference_name, name), (&self.reference_url, url)] {
            input.update(cx, |input, cx| input.set_value(value, window, cx));
        }
        self.reference_form = Some(form);
        self.reference_name.focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    /// Saves what the open form says, checked here before the hub is asked.
    pub(crate) fn submit_reference(&mut self, cx: &mut Context<Self>) {
        let Some(form) = self.reference_form.clone() else {
            return;
        };
        let name = self.reference_name.read(cx).value().to_string();
        let url = self.reference_url.read(cx).value().to_string();
        let current = self
            .state
            .reference_links(&form.space, &form.project)
            .to_vec();
        match edited_references(&current, form.original.as_ref(), &name, &url) {
            Ok(links) => {
                let done = format!("Saved {}", name.trim());
                self.save_references(form, current, links, done, cx);
            }
            Err(why) => {
                self.state.report(Activity::Failed(why));
                cx.notify();
            }
        }
    }

    /// Replaces `current` with `links` in `form`'s project, and closes the
    /// form if it is still the one open.
    fn save_references(
        &mut self,
        form: ReferenceForm,
        current: Vec<ReferenceLink>,
        links: Vec<ReferenceLink>,
        done: String,
        cx: &mut Context<Self>,
    ) {
        if self.reference_saving {
            return;
        }
        self.reference_saving = true;
        self.state.report(Activity::Working(format!(
            "Saving the reference links of {} / {}…",
            form.space, form.project
        )));
        let core = Arc::clone(&self.core);
        self.run(
            async move {
                let saved = core
                    .read()
                    .await
                    .set_reference_links(Some(&form.space), Some(&form.project), current, links)
                    .await;
                (form, saved)
            },
            move |this, (form, saved), cx| {
                this.reference_saving = false;
                match saved {
                    Ok(project) => {
                        if this.reference_form.as_ref() == Some(&form) {
                            this.reference_form = None;
                        }
                        this.state.report(Activity::Done(format!(
                            "{done}. Tasks that start from now on use the new list."
                        )));
                        this.state.project_updated(&form.space, project);
                        // A refresh under way may have read the old list.
                        this.refresh(cx);
                    }
                    Err(error) => {
                        this.state.report(Activity::Failed(describe(&error)));
                        // Another app may have changed the list.
                        this.refresh(cx);
                    }
                }
            },
            cx,
        );
        cx.notify();
    }
}
