//! Selectable Markdown and its disclosure control.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, LazyLock};

use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::clipboard::Clipboard;
use gpui_kit::component::text::{
    MarkdownExtensions, MarkdownNode, MarkdownParseContext, MarkdownPlugin, TextView,
    TextViewState, TextViewStyle, markdown_ast::Node,
};
use gpui_kit::component::{Sizable as _, v_flex};
use gpui_kit::*;
use threadlane_core::ids::{DecisionId, RepositoryId};
use threadlane_desktop::{
    Activity, ProseLimit, Reference, When, describe, github_pull_url, load_decision_link,
    markdown_source_for,
};

use super::button;
use crate::tokens::{TYPE_BODY, XS};
use crate::{Desktop, Screen, Tab};

// Only the kit's Markdown constructs may create formatted content or actions.
struct LiteralMarkup {
    block: bool,
}

impl MarkdownPlugin for LiteralMarkup {
    fn is_block(&self) -> bool {
        self.block
    }

    fn name(&self) -> &str {
        "threadlane-literal-markup"
    }

    fn parse(&self, node: &Node, context: &MarkdownParseContext<'_>) -> Option<MarkdownNode> {
        if matches!(
            node,
            Node::Html(_) | Node::Image(_) | Node::ImageReference(_)
        ) {
            Some(MarkdownNode::new(self.name(), ()).text(context.node_source(node)?.to_owned()))
        } else {
            None
        }
    }
}

/// Shared Markdown extensions so every `Prose` frame reuses one revision and
/// avoids reallocating plugins and triggering parser-config checks per frame.
static PROSE_EXTENSIONS: LazyLock<MarkdownExtensions> = LazyLock::new(|| {
    MarkdownExtensions::default()
        .plugin(LiteralMarkup { block: true })
        .plugin(LiteralMarkup { block: false })
});

/// Shared heading scale for prose views.
static PROSE_STYLE: LazyLock<TextViewStyle> = LazyLock::new(|| {
    TextViewStyle::default().heading_font_size(|level, base| {
        base * match level {
            1 => 1.25,
            2 => 1.15,
            3 => 1.075,
            _ => 1.0,
        }
    })
});

/// Retains parsed `TextViewState` entities across virtualized scroll frames so
/// scrolling a long task up and down never re-parses or pops in Markdown rows
/// that left the viewport.
#[derive(Default)]
pub(crate) struct ProseCache {
    entries: HashMap<SharedString, CachedProse>,
}

impl ProseCache {
    pub(crate) fn clear(&mut self) {
        self.entries.clear();
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }

    #[cfg(test)]
    pub(crate) fn entity_id(&self, id: &str) -> Option<EntityId> {
        self.entries.get(id).map(|entry| entry.view.entity_id())
    }
}

#[derive(IntoElement)]
pub(crate) struct Prose {
    id: SharedString,
    raw: String,
    when: When,
    space: String,
    github_repo: Option<String>,
    desktop: WeakEntity<Desktop>,
    cache: Option<Rc<RefCell<ProseCache>>>,
    limit: ProseLimit,
    expanded: bool,
}

fn local_day(when: When) -> i64 {
    (when.now.as_millis().div_euclid(60_000) + when.offset_minutes).div_euclid(24 * 60)
}

impl Desktop {
    pub(crate) fn prose(
        &self,
        id: impl Into<SharedString>,
        space: &str,
        project: Option<&str>,
        text: String,
        cx: &Context<Self>,
    ) -> Prose {
        self.prose_among(id, space, project, None, text, cx)
    }

    pub(crate) fn prose_with(
        &self,
        desktop: &WeakEntity<Self>,
        cache: Option<&Rc<RefCell<ProseCache>>>,
        id: impl Into<SharedString>,
        space: &str,
        project: Option<&str>,
        text: String,
    ) -> Prose {
        self.prose_among_with(desktop, cache, id, space, project, None, text)
    }

    /// Prose whose bare `#N` resolves among `repositories` of `project`, such
    /// as a task's attached repositories; `None` means all of the project's.
    pub(crate) fn prose_among(
        &self,
        id: impl Into<SharedString>,
        space: &str,
        project: Option<&str>,
        repositories: Option<&[RepositoryId]>,
        text: String,
        cx: &Context<Self>,
    ) -> Prose {
        self.prose_among_with(
            &cx.entity().downgrade(),
            None,
            id,
            space,
            project,
            repositories,
            text,
        )
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "internal helper forwarding desktop handle, prose cache, and repository link scope"
    )]
    pub(crate) fn prose_among_with(
        &self,
        desktop: &WeakEntity<Self>,
        cache: Option<&Rc<RefCell<ProseCache>>>,
        id: impl Into<SharedString>,
        space: &str,
        project: Option<&str>,
        repositories: Option<&[RepositoryId]>,
        text: String,
    ) -> Prose {
        let id = id.into();
        let when = self.when();
        let github_repo = project.and_then(|project| {
            self.state
                .github_repository_among(space, project, repositories)
        });
        Prose {
            id: id.clone(),
            raw: text,
            when,
            space: space.to_owned(),
            github_repo,
            desktop: desktop.clone(),
            cache: cache.cloned(),
            limit: ProseLimit::Full,
            expanded: self.state.message_expanded(&id),
        }
    }

    pub(crate) fn open_prose_link(
        &mut self,
        space: &str,
        github_repo: Option<&str>,
        reference: Reference<'_>,
        cx: &mut Context<Self>,
    ) {
        match reference {
            Reference::Task(task) => self.go(
                Screen::Task {
                    space: space.to_owned(),
                    task,
                },
                cx,
            ),
            Reference::Decision(id) => self.open_linked_decision(space, id, cx),
            Reference::Github(repo, number) => {
                if let Some(repo) = repo.or(github_repo) {
                    cx.open_url(&github_pull_url(repo, number));
                }
            }
            Reference::Web(url) => cx.open_url(url),
        }
    }

    fn open_linked_decision(&mut self, space: &str, id: DecisionId, cx: &mut Context<Self>) {
        if let Some(project) = self.state.reference_project(space, id) {
            self.reveal_decision_link(space.to_owned(), project.to_owned(), id, cx);
            return;
        }
        let mut projects: Vec<_> = self
            .state
            .targets()
            .into_iter()
            .filter_map(|(name, project)| (name == space).then_some(project.to_owned()))
            .collect();
        let current_project = match &self.screen {
            Screen::Project { project, .. } => Some(project.as_str()),
            Screen::Task { space, task } => self
                .state
                .task(space, *task)
                .map(|task| task.summary.project.as_str()),
            _ => None,
        };
        if let Some(index) =
            current_project.and_then(|name| projects.iter().position(|project| project == name))
        {
            projects.swap(0, index);
        }
        self.state
            .report(Activity::Working(format!("Looking for {id}…")));
        let core = Arc::clone(&self.core);
        let space = space.to_owned();
        let start = self.screen.clone();
        self.run(
            async move {
                let result = load_decision_link(&*core.read().await, &space, projects, id).await;
                (space, result)
            },
            move |this, (space, result), cx| match result {
                Ok(Some(link)) => {
                    let project = this.state.apply_decision_link(link);
                    this.state.report(Activity::Done(format!("Found {id}.")));
                    if this.screen == start {
                        this.reveal_decision_link(space, project, id, cx);
                    }
                }
                Ok(None) => this
                    .state
                    .report(Activity::Failed(format!("Could not find {id} in {space}."))),
                Err(error) => this.state.report(Activity::Failed(describe(&error))),
            },
            cx,
        );
        cx.notify();
    }

    fn reveal_decision_link(
        &mut self,
        space: String,
        project: String,
        id: DecisionId,
        cx: &mut Context<Self>,
    ) {
        let screen = Screen::Project {
            space: space.clone(),
            project,
            tab: Tab::Conversation,
        };
        self.go(screen, cx);
        self.conversation_follow.set(false);
        self.reveal_linked_decision = Some(threadlane_desktop::DecisionKey { space, id });
        self.scroll_to_decision
            .set(crate::keyboard::DecisionScroll::Card);
    }
}

impl Prose {
    pub(crate) fn limit(mut self, limit: ProseLimit) -> Self {
        self.limit = limit;
        self
    }
}

struct CachedProse {
    raw: String,
    day: i64,
    offset_minutes: i64,
    github_repo: Option<String>,
    view: Entity<TextViewState>,
}

impl RenderOnce for Prose {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let day = local_day(self.when);
        let offset_minutes = self.when.offset_minutes;
        let state = if let Some(cache) = self.cache {
            let mut cache = cache.borrow_mut();
            if let Some(entry) = cache.entries.get_mut(&self.id) {
                if entry.raw != self.raw
                    || entry.day != day
                    || entry.offset_minutes != offset_minutes
                    || entry.github_repo != self.github_repo
                {
                    let source = markdown_source_for(
                        &self.raw,
                        Some(&self.when),
                        self.github_repo.as_deref(),
                    );
                    entry.raw = self.raw;
                    entry.day = day;
                    entry.offset_minutes = offset_minutes;
                    entry.github_repo = self.github_repo.clone();
                    entry.view.update(cx, |view, cx| view.set_text(&source, cx));
                }
                entry.view.clone()
            } else {
                let source =
                    markdown_source_for(&self.raw, Some(&self.when), self.github_repo.as_deref());
                let view = cx.new(|cx| TextViewState::markdown(&source, cx));
                cache.entries.insert(
                    self.id.clone(),
                    CachedProse {
                        raw: self.raw,
                        day,
                        offset_minutes,
                        github_repo: self.github_repo.clone(),
                        view: view.clone(),
                    },
                );
                view
            }
        } else {
            let cached = window.use_keyed_state(self.id.clone(), cx, |_, cx| {
                let source =
                    markdown_source_for(&self.raw, Some(&self.when), self.github_repo.as_deref());
                CachedProse {
                    raw: self.raw.clone(),
                    day,
                    offset_minutes,
                    github_repo: self.github_repo.clone(),
                    view: cx.new(|cx| TextViewState::markdown(&source, cx)),
                }
            });
            let needs_update = {
                let entry = cached.read(cx);
                entry.raw != self.raw
                    || entry.day != day
                    || entry.offset_minutes != offset_minutes
                    || entry.github_repo != self.github_repo
            };
            if needs_update {
                let source =
                    markdown_source_for(&self.raw, Some(&self.when), self.github_repo.as_deref());
                let raw = self.raw;
                let github_repo = self.github_repo.clone();
                cached.update(cx, |entry, cx| {
                    entry.raw = raw;
                    entry.day = day;
                    entry.offset_minutes = offset_minutes;
                    entry.github_repo = github_repo;
                    entry.view.update(cx, |view, cx| view.set_text(&source, cx));
                });
            }
            cached.read(cx).view.clone()
        };
        let (cap, label) = self
            .limit
            .disclosure(self.expanded, state.read(cx).is_clamped());
        let id = self.id.clone();
        let desktop = self.desktop.clone();
        let space = self.space.clone();
        let github_repo = self.github_repo.clone();
        let mut view = TextView::new(&state)
            .style(PROSE_STYLE.clone())
            .selectable(true)
            .markdown_extensions(PROSE_EXTENSIONS.clone())
            .code_block_actions(|block, _, _| {
                Clipboard::new("copy-code")
                    .accessibility_label("Copy code")
                    .value(block.code())
            })
            .on_link_click(move |url, event, _, cx| {
                let activate = match event {
                    ClickEvent::Mouse(click) => {
                        matches!(click.up.button, MouseButton::Left | MouseButton::Middle)
                    }
                    ClickEvent::Keyboard(_) => true,
                    ClickEvent::Touch(click) => !click.long_press,
                };
                if activate && let Some(reference) = Reference::from_link(url) {
                    let _gone = desktop.update(cx, |view, cx| {
                        view.open_prose_link(&space, github_repo.as_deref(), reference, cx)
                    });
                }
            })
            .w_full();
        if let Some(lines) = cap {
            view = view.max_lines(lines);
        }
        v_flex()
            .w_full()
            .min_w_0()
            .gap(XS)
            .text_size(TYPE_BODY)
            .child(view)
            .children(label.map(|label| {
                button("toggle-prose")
                    .ghost()
                    .small()
                    .self_start()
                    .tab_stop(true)
                    .label(label)
                    .on_click(move |_, _, cx| {
                        let _gone = self.desktop.update(cx, |view, cx| {
                            view.state.toggle_message(&self.id);
                            cx.notify();
                        });
                    })
            }))
            .id(id)
    }
}
