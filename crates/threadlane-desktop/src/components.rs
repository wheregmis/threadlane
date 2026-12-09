//! Common desktop surfaces and controls, built on GPUI Kit.

use std::time::Duration;

use gpui_kit as gpui;
use gpui_kit::component::badge::Badge;
use gpui_kit::component::button::{Button, ButtonCustomVariant, ButtonVariants as _};
use gpui_kit::component::group_box::GroupBox;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::tag::Tag;
use gpui_kit::component::{ActiveTheme as _, Icon, Selectable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::{
    Animation, AnimationExt as _, App, AppContext as _, Context, Div, ElementId, Entity,
    FontWeight, IntoElement, ParentElement as _, Render, RenderOnce, SharedString, Styled as _,
    Task, WeakEntity, Window, div, pulsating_between,
};

pub(crate) mod chat_images;
pub(crate) mod composer;
mod diff;
pub(crate) mod graph_canvas;
mod prose;
pub(crate) use prose::ProseCache;
mod review;

use crate::Desktop;
use crate::icons::AppIcon;
use crate::tokens::{
    BADGE_RADIUS, BAR_HEIGHT, CONTROL_HEIGHT, DOT_SIZE, ICON_BUTTON_RADIUS, MD, ROW_HEIGHT,
    SCROLLBAR_GUTTER, SM, SMALL_CONTROL_HEIGHT, Status, TABULAR, TITLE_LEADING, TYPE_BODY,
    TYPE_META, TYPE_PAGE_TITLE, TYPE_SECTION, XS, XXL, XXS,
};

/// Standard push button. Inherits the active theme's corner radius.
pub(super) fn button(id: impl Into<ElementId>) -> Button {
    Button::new(id)
}

/// A named and tooltip-labelled icon-only command.
pub(super) fn icon_button(id: impl Into<ElementId>, icon: AppIcon, name: String) -> Button {
    button(id)
        .ghost()
        .small()
        .size(SMALL_CONTROL_HEIGHT)
        .rounded(ICON_BUTTON_RADIUS)
        .icon(icon)
        .accessibility_label(name.clone())
        .tooltip(name)
}

/// Standard single-line field. Inherits the active theme's corner radius.
pub(super) fn field(state: &Entity<InputState>) -> Input {
    Input::new(state).text_size(TYPE_BODY)
}

/// A kit Badge anchored on a small tinted circle.
pub(super) fn status_dot(status: Status, cx: &App) -> Div {
    let (ink, tint) = status.colors(cx.theme());
    let frame = h_flex()
        .justify_center()
        .flex_none()
        .size(TYPE_META)
        .rounded_full();
    // Waiting its turn is a hollow ring: it has not started, so nothing fills it.
    if status == Status::Idle {
        return frame.child(
            div()
                .size(DOT_SIZE)
                .rounded_full()
                .border_1()
                .border_color(ink),
        );
    }
    frame
        .bg(tint)
        .child(Badge::new().dot().color(ink).child(div().size(DOT_SIZE)))
}

fn status_icon(status: Status) -> AppIcon {
    match status {
        Status::Running => AppIcon::Play,
        Status::Waiting => AppIcon::Clock,
        Status::Done => AppIcon::Check,
        Status::Failed => AppIcon::X,
        Status::Idle => AppIcon::CircleDashed,
    }
}

/// A count badge for nonempty collections.
pub(super) fn count(value: usize, cx: &App) -> Option<Tag> {
    (value != 0).then(|| count_badge(value.to_string(), cx))
}

/// An in-flow badge when zero or a fraction carries meaning.
pub(super) fn count_badge(value: impl Into<SharedString>, cx: &App) -> Tag {
    Tag::custom(cx.theme().muted, cx.theme().foreground, cx.theme().muted)
        .small()
        .rounded(BADGE_RADIUS)
        .text_size(TYPE_META)
        .py(XXS)
        .font_features(TABULAR.clone())
        .child(div().text_right().child(value.into()))
}

/// A task or run label on the status tint for the active theme.
pub(super) fn status_badge(label: impl Into<SharedString>, status: Status, cx: &App) -> Tag {
    let (ink, tint) = status.colors(cx.theme());
    Tag::custom(tint, status.text(cx.theme()), tint.opacity(0.))
        .small()
        .rounded_full()
        .text_size(TYPE_META)
        .font_weight(FontWeight::MEDIUM)
        .gap(XS)
        .font_features(TABULAR.clone())
        .child(Icon::new(status_icon(status)).xsmall().text_color(ink))
        .child(label.into())
}

/// Section title with an optional trailing count or action.
pub(super) fn section(text: impl Into<SharedString>) -> Div {
    h_flex()
        .justify_between()
        .gap(SM)
        .min_w_0()
        .text_size(TYPE_SECTION)
        .font_weight(FontWeight::SEMIBOLD)
        .child(div().min_w_0().child(text.into()))
}

/// Shared page header with a title, optional chips, and trailing actions.
pub(super) fn page_header(
    title: impl Into<SharedString>,
    chips: Option<Div>,
    actions: Option<Div>,
) -> Div {
    h_flex()
        .w_full()
        .min_h(BAR_HEIGHT)
        .flex_none()
        .gap(MD)
        .justify_between()
        .child(
            v_flex()
                .flex_1()
                .gap(XS)
                .min_w_0()
                .child(
                    div()
                        .min_w_0()
                        .text_size(TYPE_PAGE_TITLE)
                        .line_height(TITLE_LEADING)
                        .font_weight(FontWeight::BOLD)
                        .child(title.into()),
                )
                .children(chips),
        )
        .children(actions.map(|actions| actions.flex_none().min_h(SMALL_CONTROL_HEIGHT)))
}

/// The shared title treatment for a page without actions.
pub(super) fn heading(text: impl Into<SharedString>) -> Div {
    page_header(text, None, None)
}

/// Navigation row with a kit Button's hover, focus, and selected state.
pub(super) fn row(
    id: impl Into<ElementId>,
    icon: AppIcon,
    label: impl Into<SharedString>,
    trailing: Option<SharedString>,
    running: bool,
    selected: bool,
    cx: &App,
) -> Button {
    let label = label.into();
    let mut name = trailing
        .as_ref()
        .map_or_else(|| label.to_string(), |value| format!("{label}, {value}"));
    if running {
        name.push_str(", running");
    }
    let style = ButtonCustomVariant::new(cx)
        .foreground(cx.theme().sidebar_foreground)
        .hover(cx.theme().muted)
        .active(cx.theme().sidebar_accent);
    button(id)
        .custom(style)
        .rounded(cx.theme().radius)
        .w_full()
        .h(ROW_HEIGHT)
        .selected(selected)
        // The dot is colour only: say what it means on hover too.
        .tooltip(if running {
            format!("{label} · work running")
        } else {
            label.to_string()
        })
        .accessibility_label(name)
        .child(
            h_flex()
                .w_full()
                .min_w_0()
                .gap(SM)
                .child(Icon::new(icon).small())
                .child(div().flex_1().min_w_0().truncate().child(label))
                .children(running.then(|| status_dot(Status::Running, cx)))
                .children(trailing.map(|value| count_badge(value, cx))),
        )
}

/// A compact title and elapsed time, with status kept adjacent to the title.
pub(super) fn work_label(
    id: String,
    title: String,
    elapsed: Option<String>,
    status: Status,
    cx: &App,
) -> Div {
    // The id and elapsed time share a line above the title, so every card's
    // title starts at the same place and wraps as a block.
    v_flex()
        .w_full()
        .gap(XS)
        .min_w_0()
        .child(
            h_flex()
                .w_full()
                .gap(XS)
                .items_center()
                .child(status_dot(status, cx))
                .child(meta(id, cx).font_features(TABULAR.clone()))
                .child(div().flex_1())
                .children(elapsed.map(|elapsed| meta(elapsed, cx).font_features(TABULAR.clone()))),
        )
        .child(
            div()
                .whitespace_normal()
                .font_weight(FontWeight::MEDIUM)
                .child(title),
        )
}

/// The shared bordered surface for groups and cards.
pub(super) fn card(cx: &App) -> GroupBox {
    GroupBox::new()
        .min_w_0()
        .rounded(cx.theme().radius)
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().group_box)
        .p(MD)
        .content_style(v_flex().gap(SM).style().clone())
}

#[derive(IntoElement)]
pub(crate) struct Elapsed {
    id: SharedString,
    since: threadlane_core::time::Timestamp,
    asked: bool,
}

impl Elapsed {
    pub(crate) fn new(id: String, since: threadlane_core::time::Timestamp) -> Self {
        Self {
            id: id.into(),
            since,
            asked: false,
        }
    }
    pub(crate) fn asked(mut self) -> Self {
        self.asked = true;
        self
    }
}

impl RenderOnce for Elapsed {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        // Keyed state observes its entity and invalidates the parent. Keep
        // the ticking view inside it so a tick only invalidates the label.
        let state = window.use_keyed_state(self.id, cx, |_, cx| {
            cx.new(|_| ElapsedLabel {
                since: self.since,
                asked: self.asked,
                _tick: None,
            })
        });
        let label = state.read(cx).clone();
        label.update(cx, |label, cx| {
            if label.since != self.since || label.asked != self.asked {
                label.since = self.since;
                label.asked = self.asked;
                cx.notify();
            }
        });
        label
    }
}

struct ElapsedLabel {
    since: threadlane_core::time::Timestamp,
    asked: bool,
    _tick: Option<Task<()>>,
}

impl Render for ElapsedLabel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        use threadlane_core::time::{Clock as _, SystemClock};
        let elapsed = SystemClock.now().saturating_since(self.since);
        let remaining = 60_000 - elapsed.as_millis() as u64 % 60_000;
        self._tick = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(remaining))
                .await;
            let _ = this.update(cx, |_, cx| cx.notify());
        }));
        let duration = threadlane_desktop::duration(elapsed);
        if self.asked {
            meta(format!("Asked {duration} ago"), cx)
        } else {
            meta(duration, cx).text_right()
        }
    }
}

/// Muted secondary copy.
pub(super) fn meta(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .min_w_0()
        .text_size(TYPE_META)
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

/// A quiet sentence and optional hint for an empty region.
pub(super) fn empty_state(sentence: impl Into<SharedString>, hint: Option<&str>, cx: &App) -> Div {
    v_flex()
        .gap(XS)
        .py(XXL)
        .text_color(cx.theme().muted_foreground)
        .child(div().text_size(TYPE_BODY).child(sentence.into()))
        .children(hint.map(|hint| meta(hint.to_owned(), cx)))
}

/// A decision surface; wrap the filled surface in [`decision_ring`].
pub(super) fn decision_surface(proposal: bool, cx: &App) -> Div {
    use gpui_kit::prelude::FluentBuilder as _;

    v_flex()
        .w_full()
        .min_w_0()
        .flex_none()
        .rounded(cx.theme().radius)
        .border_1()
        .border_color(cx.theme().border)
        .when(proposal, |surface| surface.border_dashed())
        .bg(cx.theme().group_box)
        .p(MD)
        .gap(SM)
}

/// The keyboard selection ring around a filled decision surface.
pub(super) fn decision_ring(surface: Div, current: bool, cx: &App) -> Div {
    v_flex()
        .w_full()
        .flex_none()
        .p(XXS)
        .rounded(cx.theme().radius + XXS)
        .border_1()
        .border_color(if current {
            cx.theme().ring
        } else {
            cx.theme().ring.opacity(0.)
        })
        .child(surface)
}

/// A key displayed on an option or in the keyboard shortcuts dialog.
pub(super) fn key_hint(label: impl Into<SharedString>, cx: &App) -> Div {
    meta(label, cx)
        .flex_none()
        .rounded(crate::tokens::KEY_RADIUS)
        .bg(cx.theme().muted)
        .px(XS)
        .py(XXS)
        .font_family(cx.theme().mono_font_family.clone())
}

/// The question is the main text of the decision.
pub(super) fn decision_title(question: String) -> Div {
    div()
        .text_size(crate::tokens::TYPE_EMPHASIS)
        .font_weight(FontWeight::SEMIBOLD)
        .min_w_0()
        .child(question)
}

/// A full-width option with space for wrapped text and a trailing key.
pub(super) fn decision_option(
    id: impl Into<ElementId>,
    label: String,
    recommended: bool,
    chosen: bool,
    dimmed: bool,
    key: Option<String>,
    cx: &App,
) -> Button {
    use gpui_kit::prelude::FluentBuilder as _;

    button(id)
        .outline()
        .size(CONTROL_HEIGHT)
        .w_full()
        .min_h(CONTROL_HEIGHT)
        .py(XS)
        .tab_stop(true)
        .accessibility_label(if recommended {
            format!("{label}, Recommended")
        } else {
            label.clone()
        })
        .child(
            h_flex()
                .w_full()
                .min_w_0()
                .gap(SM)
                .when(dimmed, |row| row.opacity(crate::tokens::UNCHOSEN_OPACITY))
                .when(chosen, |row| row.text_color(cx.theme().foreground))
                .when(chosen, |row| {
                    row.child(Icon::new(AppIcon::Check).small().flex_none())
                })
                .child(
                    h_flex()
                        .flex_1()
                        .min_w_0()
                        .flex_wrap()
                        .gap(XS)
                        .child(div().min_w_0().whitespace_normal().child(label))
                        .when(recommended, |row| row.child(count_badge("Recommended", cx))),
                )
                .children(key.map(|label| key_hint(label, cx))),
        )
}

/// Wraps an event callback against a weak `Desktop` handle without mutating or
/// recording a write dependency on `Desktop` during render.
pub(crate) fn desktop_listener<E>(
    desktop: &WeakEntity<Desktop>,
    f: impl Fn(&mut Desktop, &E, &mut Window, &mut Context<Desktop>) + 'static,
) -> impl Fn(&E, &mut Window, &mut App) + 'static {
    let desktop = desktop.clone();
    move |event: &E, window: &mut Window, cx: &mut App| {
        let _gone = desktop.update(cx, |this, cx| f(this, event, window, cx));
    }
}

/// Pulsing status dot isolated in its own view entity so animation ticks only
/// repaint the dot rather than invalidating the enclosing screen or scroll layer.
#[derive(IntoElement)]
pub(crate) struct PulseDot {
    id: SharedString,
    status: Status,
}

impl PulseDot {
    pub(crate) fn new(id: impl Into<SharedString>, status: Status) -> Self {
        Self {
            id: id.into(),
            status,
        }
    }
}

impl RenderOnce for PulseDot {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = self.id.clone();
        let status = self.status;
        let state = window.use_keyed_state(self.id, cx, |_, cx| {
            (cx.new(|_| PulseDotView { id, status }), status)
        });
        let (view, cached_status) = state.read(cx).clone();
        if cached_status != status {
            state.update(cx, |slot, _| slot.1 = status);
            view.update(cx, |dot, cx| {
                dot.status = status;
                cx.notify();
            });
        }
        view.cached(
            gpui_kit::StyleRefinement::default()
                .size(TYPE_META)
                .flex_none(),
        )
    }
}

struct PulseDotView {
    id: SharedString,
    status: Status,
}

impl Render for PulseDotView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        status_dot(self.status, cx).with_animation(
            self.id.clone(),
            Animation::new(Duration::from_millis(1600))
                .repeat()
                .with_max_fps(20.0)
                .with_easing(pulsating_between(0.35, 1.0)),
            |dot, delta| dot.opacity(delta),
        )
    }
}

/// A vertical scrolling region with room for its overlay scrollbar.
pub(super) fn decision_scroller(
    id: &'static str,
    content: Div,
    handle: &gpui_kit::ScrollHandle,
) -> Div {
    use gpui_kit::component::InteractiveElementExt as _;
    use gpui_kit::component::scroll::ScrollableElement as _;
    use gpui_kit::{InteractiveElement as _, StatefulInteractiveElement as _};

    div()
        .relative()
        .flex_1()
        .min_h_0()
        .min_w_0()
        .child(
            div()
                .id(id)
                .size_full()
                .overflow_y_scroll()
                .lock_scroll_axis()
                .track_scroll(handle)
                .child(content.w_full().min_h_full().pr(SCROLLBAR_GUTTER)),
        )
        .vertical_scrollbar(handle)
}
