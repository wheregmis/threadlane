//! One decision card for Home, project conversation, and task screens.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::menu::ContextMenuExt as _;

use super::menu_item;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use threadlane_desktop::{DecisionChoice, DecisionDisplay, ProseLimit, Queued, When};

use crate::Desktop;
use crate::components::{
    ProseCache, button, count_badge, decision_option, decision_ring, decision_surface,
    decision_title, desktop_listener, field, meta, status_badge,
};
use crate::keyboard::DecisionScroll;
use crate::menus::{DecisionShortcut, shortcut_hint};
use crate::tokens::{Status, XS};
use threadlane_desktop::DecisionCommand;

pub(super) type PendingRevealBounds = Rc<Cell<Option<(DecisionScroll, Bounds<Pixels>)>>>;

#[derive(Clone)]
pub(super) enum DecisionRevealTarget {
    None,
    Scroll(ScrollHandle),
    List {
        list_state: ListState,
        pending_bounds: PendingRevealBounds,
    },
}

fn reveal_delta(bounds: Bounds<Pixels>, viewport: Bounds<Pixels>) -> Pixels {
    if bounds.top() < viewport.top() || bounds.size.height > viewport.size.height {
        viewport.top() - bounds.top()
    } else {
        (viewport.bottom() - bounds.bottom()).min(Pixels::ZERO)
    }
}

impl Desktop {
    pub(super) fn decision(&self, queued: &Queued, when: &When, cx: &mut Context<Self>) -> Div {
        let project = self
            .state
            .project_name(&queued.space, queued.decision.project_id)
            .unwrap_or("?");
        self.decision_display(self.state.present_decision(queued, project, when), cx)
    }

    pub(super) fn decision_display(&self, display: DecisionDisplay, cx: &mut Context<Self>) -> Div {
        self.decision_display_with(
            &cx.entity().downgrade(),
            None,
            display,
            DecisionRevealTarget::Scroll(self.decision_scroll.clone()),
            cx,
        )
    }

    pub(super) fn decision_display_with(
        &self,
        desktop: &WeakEntity<Self>,
        prose_cache: Option<&Rc<RefCell<ProseCache>>>,
        display: DecisionDisplay,
        reveal_target: DecisionRevealTarget,
        cx: &App,
    ) -> Div {
        let DecisionDisplay {
            key,
            project,
            question,
            body,
            options,
            origin,
            asked,
            asked_at,
            contents,
            record,
            current,
            show_note,
            always,
            answering,
        } = display;
        let menu_id = key.id;
        let menu_view = desktop.clone();
        let prefix = format!("{}-{}", key.space, key.id);
        let copy_id = self
            .copyable_with(desktop, format!("copy-{prefix}"), key.id.to_string())
            .font_family(cx.theme().mono_font_family.clone())
            .tab_stop(true);
        let option_rows = options
            .into_iter()
            .enumerate()
            .map(|(index, option)| {
                let choice = DecisionChoice {
                    key: key.clone(),
                    option: option.clone(),
                };
                let chosen = record
                    .as_ref()
                    .is_some_and(|record| record.chosen == Some(index));
                let hint = record
                    .is_none()
                    .then(|| shortcut_hint(cx, &DecisionShortcut(DecisionCommand::Pick(index))))
                    .flatten();
                decision_option(
                    SharedString::from(format!("option-{prefix}-{index}")),
                    option,
                    contents.recommended == Some(index),
                    chosen,
                    record.is_some() && !chosen,
                    hint.clone(),
                    cx,
                )
                .disabled(record.is_some() || answering)
                .when_some(hint, |button, hint| {
                    button.tooltip(format!(
                        "Choose this option when the card is current  {hint}"
                    ))
                })
                .on_click(desktop_listener(desktop, move |this, _, _, cx| {
                    this.submit_decision(choice.clone(), cx)
                }))
            })
            .collect::<Vec<_>>();
        let mut card = decision_surface(contents.dashed, cx)
            .child(
                h_flex()
                    .gap(XS)
                    .flex_wrap()
                    .children(
                        record
                            .is_none()
                            .then(|| status_badge("Needs you", Status::Waiting, cx)),
                    )
                    .child(copy_id)
                    .child(meta(origin, cx))
                    .children(contents.chip.map(|chip| count_badge(chip, cx)))
                    .child(asked_at.map_or_else(
                        || meta(asked, cx).into_any_element(),
                        |at| {
                            crate::components::Elapsed::new(format!("asked-{prefix}"), at)
                                .asked()
                                .into_any_element()
                        },
                    )),
            )
            .child(decision_title(question))
            .children(body.map(|body| {
                self.prose_with(
                    desktop,
                    prose_cache,
                    format!("question-{prefix}"),
                    &key.space,
                    Some(&project),
                    body,
                )
                .limit(ProseLimit::Question)
            }))
            .children(contents.context.map(|line| {
                self.decision_context_with(
                    desktop,
                    prose_cache,
                    format!("context-{prefix}"),
                    &key.space,
                    &project,
                    line,
                    cx,
                )
            }))
            .children(contents.details.into_iter().map(|line| div().child(line)))
            .children(contents.diff.as_ref().map(|diff| {
                self.diff_preview_with(desktop, format!("decision-{prefix}"), diff, cx)
            }))
            .children(contents.would_run_as.map(|line| {
                self.decision_context_with(
                    desktop,
                    prose_cache,
                    format!("would-run-{prefix}"),
                    &key.space,
                    &project,
                    line,
                    cx,
                )
            }))
            .child(v_flex().gap(XS).children(option_rows));
        if let Some(record) = record {
            card = card
                .child(meta(record.status, cx))
                .children(record.note.map(|note| {
                    self.prose_with(
                        desktop,
                        prose_cache,
                        format!("note-{prefix}"),
                        &key.space,
                        Some(&project),
                        note,
                    )
                }));
        } else if show_note {
            if let Some((note, _)) = self.decision_inputs.get(&key) {
                card = card.child(v_flex().gap(XS).child(contents.note_label).child(
                    self.reveal_decision_part(
                        field(note).aria_label(contents.note_label),
                        current,
                        DecisionScroll::Note,
                        &reveal_target,
                    ),
                ));
            }
        } else {
            let reply = key.clone();
            card = card.child(
                button(SharedString::from(format!("instructions-{prefix}")))
                    .ghost()
                    .small()
                    .tab_stop(true)
                    .self_start()
                    .label("Other instructions…")
                    .when_some(
                        shortcut_hint(cx, &DecisionShortcut(DecisionCommand::Reply)),
                        |button, hint| button.tooltip(format!("Other instructions…  {hint}")),
                    )
                    .on_click(desktop_listener(desktop, move |this, _, window, cx| {
                        this.state.reveal_decision_note(reply.clone());
                        this.focus_decision_note(&reply, window, cx);
                    })),
            );
        }
        let linked = self.reveal_linked_decision.as_ref() == Some(&key);
        if let Some((label, checked)) = always {
            card = card.child(
                Checkbox::new(SharedString::from(format!("always-{prefix}")))
                    .checked(checked)
                    .label(label.clone())
                    .accessibility_label(label)
                    .on_click(desktop_listener(desktop, move |this, _: &bool, _, cx| {
                        this.state.toggle_always(&key.space, key.id);
                        cx.notify();
                    })),
            );
        }
        self.reveal_decision_part(
            decision_ring(card, current, cx)
                .id(SharedString::from(format!("decision-menu-{prefix}")))
                .context_menu(move |menu, _, _| {
                    menu.item(menu_item(&menu_view, "Copy id", move |this, _, cx| {
                        this.copy(menu_id.to_string(), cx)
                    }))
                }),
            linked || (current && self.reveal_linked_decision.is_none()),
            DecisionScroll::Card,
            &reveal_target,
        )
    }

    fn reveal_decision_part(
        &self,
        element: impl IntoElement,
        current: bool,
        part: DecisionScroll,
        target: &DecisionRevealTarget,
    ) -> Div {
        let request = self.scroll_to_decision.clone();
        // Only attach `on_children_prepainted` on the single frame a reveal is
        // pending; leaving it attached every frame opts the scroll container
        // out of `gpui-fast` scroll layers via `note_uncarried`.
        let pending =
            current && request.get() == part && !matches!(target, DecisionRevealTarget::None);
        let target = target.clone();
        div()
            .w_full()
            .flex_none()
            .child(element)
            .when(pending, |div| {
                div.on_children_prepainted(move |children, window, cx| {
                    if request.get() != part {
                        return;
                    }
                    let Some(bounds) = children.first().copied() else {
                        return;
                    };
                    match target.clone() {
                        DecisionRevealTarget::None => {}
                        DecisionRevealTarget::Scroll(scroll) => {
                            request.set(DecisionScroll::None);
                            let delta = reveal_delta(bounds, scroll.bounds());
                            if delta != Pixels::ZERO {
                                window.on_next_frame(move |window, _| {
                                    let offset = scroll.offset();
                                    let y = (offset.y + delta)
                                        .clamp(-scroll.max_offset().y, Pixels::ZERO);
                                    scroll.set_offset(point(offset.x, y));
                                    window.refresh();
                                });
                            }
                        }
                        DecisionRevealTarget::List {
                            list_state,
                            pending_bounds,
                        } => {
                            // Defer all `ListState` reads/writes until after
                            // `List::prepaint` drops its mutable borrow and
                            // updates `viewport_bounds()`. Updating the shared
                            // cell keeps the latest bounds if `List::prepaint`
                            // runs a second autoscroll pass on the same frame.
                            let already_scheduled =
                                pending_bounds.replace(Some((part, bounds))).is_some();
                            if !already_scheduled {
                                let request = request.clone();
                                window.defer(cx, move |window, _| {
                                    let Some((pending_part, bounds)) = pending_bounds.take() else {
                                        return;
                                    };
                                    if request.get() != pending_part {
                                        return;
                                    }
                                    request.set(DecisionScroll::None);
                                    let viewport = list_state.viewport_bounds();
                                    if viewport.size.height <= Pixels::ZERO {
                                        return;
                                    }
                                    let delta = reveal_delta(bounds, viewport);
                                    if delta != Pixels::ZERO {
                                        let offset = list_state.scroll_px_offset_for_scrollbar();
                                        let max_offset = list_state.max_offset_for_scrollbar();
                                        let target_y =
                                            (offset.y + delta).clamp(-max_offset.y, Pixels::ZERO);
                                        let applied = target_y - offset.y;
                                        if applied != Pixels::ZERO {
                                            list_state.scroll_by(-applied);
                                            window.refresh();
                                        }
                                    }
                                });
                            }
                        }
                    }
                })
            })
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "internal helper forwarding weak desktop handle, optional prose cache, and reveal flag"
    )]
    fn decision_context_with(
        &self,
        desktop: &WeakEntity<Self>,
        prose_cache: Option<&Rc<RefCell<ProseCache>>>,
        id: String,
        space: &str,
        project: &str,
        line: String,
        cx: &App,
    ) -> Div {
        div()
            .text_color(cx.theme().muted_foreground)
            .child(self.prose_with(desktop, prose_cache, id, space, Some(project), line))
    }
}
