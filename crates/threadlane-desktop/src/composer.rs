//! Drafts and the delivery lifecycle for the desktop composer.

use std::collections::HashMap;

use threadlane_client::{ClientCore, ClientError, NewTaskSpec, Sent};
use threadlane_core::attachment::{ImageAttachment, check_image_budget};
use threadlane_core::model::Task;
use threadlane_core::{ids::TaskId, time::Timestamp};

use crate::mention::{Pick, drop_picks, is_chip, remap_picks};
use crate::{Activity, AppState, describe};

/// The undo window, in seconds.
pub const SEND_HOLD_SECONDS: u8 = 3;

/// Maximum characters shown in the composer's single-line reply chip excerpt.
const REPLY_EXCERPT_CHARS: usize = 120;
/// Maximum characters carried in the sent Markdown quote block.
const REPLY_QUOTE_CHARS: usize = 400;
/// Maximum lines carried in the sent Markdown quote block.
const REPLY_QUOTE_LINES: usize = 6;

/// A conversation message quoted as the reply target for a composer draft.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplyQuote {
    /// Display name of the message's author (for example, `"Lead"`, `"Space Lead"`, or `"You"`).
    pub author: String,
    /// Displayed timestamp of the message (for example, `"14:20"`).
    pub time: String,
    /// Body text of the message being answered.
    pub text: String,
}

impl ReplyQuote {
    /// Creates a reply quote for a message.
    #[must_use]
    pub fn new(
        author: impl Into<String>,
        time: impl Into<String>,
        text: impl Into<String>,
    ) -> Self {
        Self {
            author: author.into(),
            time: time.into(),
            text: text.into(),
        }
    }

    /// A short single-line excerpt for the composer's dismissible reply chip.
    #[must_use]
    pub fn excerpt(&self) -> String {
        let source = strip_leading_quote(&self.text);
        let single_line = source.split_whitespace().collect::<Vec<_>>().join(" ");
        match single_line.char_indices().nth(REPLY_EXCERPT_CHARS) {
            Some((at, _)) => format!("{}…", single_line[..at].trim_end()),
            None => single_line,
        }
    }

    /// Formats `body` with this message prefixed as a bounded Markdown quote block
    /// so the recipient knows which message is being answered without changing the
    /// hub protocol.
    #[must_use]
    pub fn format_message(&self, body: &str) -> String {
        let mut lines: Vec<String> = Vec::new();
        let author = self.author.trim();
        let time = self.time.trim();
        match (author.is_empty(), time.is_empty()) {
            (false, false) => lines.push(format!("> **{author}** · {time}")),
            (false, true) => lines.push(format!("> **{author}**")),
            (true, false) => lines.push(format!("> {time}")),
            (true, true) => {}
        }

        let source = strip_leading_quote(&self.text);
        let mut quoted_lines: Vec<String> = Vec::new();
        let mut remaining = REPLY_QUOTE_CHARS;
        let mut truncated = false;
        let mut open_fence: Option<(char, usize)> = None;

        for line in source.lines() {
            if quoted_lines.len() >= REPLY_QUOTE_LINES || remaining == 0 {
                truncated = true;
                break;
            }
            let fence_trimmed = line.trim_start_matches([' ', '\t', '>']);
            let fence_char = fence_trimmed
                .chars()
                .next()
                .filter(|ch| matches!(ch, '`' | '~'));
            let fence_len = fence_char.map_or(0, |ch| {
                fence_trimmed
                    .bytes()
                    .take_while(|byte| *byte == ch as u8)
                    .count()
            });
            let line_chars = line.chars().count();
            let taken = if line_chars > remaining {
                truncated = true;
                let cut = line
                    .char_indices()
                    .nth(remaining)
                    .map_or(line.len(), |(at, _)| at);
                remaining = 0;
                format!("{}…", line[..cut].trim_end())
            } else {
                remaining = remaining.saturating_sub(line_chars + 1);
                if fence_len >= 3 {
                    let ch = fence_char.expect("fence_len >= 3 implies a fence character");
                    match open_fence {
                        None if ch == '~' || !fence_trimmed[fence_len..].contains('`') => {
                            open_fence = Some((ch, fence_len));
                        }
                        Some((open_ch, open_len))
                            if open_ch == ch
                                && fence_len >= open_len
                                && fence_trimmed[fence_len..].trim().is_empty() =>
                        {
                            open_fence = None;
                        }
                        _ => {}
                    }
                }
                line.to_owned()
            };
            if taken.is_empty() {
                quoted_lines.push(">".to_owned());
            } else {
                quoted_lines.push(format!("> {taken}"));
            }
            if truncated {
                break;
            }
        }
        if let Some((ch, len)) = open_fence {
            let close: String = std::iter::repeat_n(ch, len).collect();
            quoted_lines.push(format!("> {close}"));
        }
        if truncated && !quoted_lines.last().is_some_and(|last| last.ends_with('…')) {
            quoted_lines.push("> …".to_owned());
        }

        lines.extend(quoted_lines);
        if lines.is_empty() {
            return body.to_owned();
        }
        let quote = lines.join("\n");
        if body.trim().is_empty() {
            quote
        } else {
            format!("{quote}\n\n{body}")
        }
    }
}

/// Drops a leading Markdown blockquote (for example, a prior reply quote) when
/// non-empty prose follows it, so replying to a reply quotes what the author
/// actually wrote rather than nesting quotes.
fn strip_leading_quote(text: &str) -> &str {
    let trimmed = text.trim();
    if !trimmed.starts_with('>') {
        return trimmed;
    }
    let mut offset = 0;
    for line in trimmed.split_inclusive('\n') {
        let line_trimmed = line.trim();
        if line_trimmed.starts_with('>') {
            offset += line.len();
        } else if line_trimmed.is_empty() {
            offset += line.len();
            break;
        } else {
            break;
        }
    }
    let rest = trimmed[offset..].trim();
    if rest.is_empty() { trimmed } else { rest }
}

/// The two existing draft fields used by the four composer placements.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Draft {
    /// Home, project board and conversation.
    Lead,
    /// Task lane.
    Task,
}

/// Where a submitted draft will go, even if the owner navigates away.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Destination {
    /// A project lead in the named space.
    Lead(String, String),
    /// A task lane in the named space.
    Task(String, TaskId),
}

impl Destination {
    /// Which input can edit this destination.
    #[must_use]
    pub fn draft(&self) -> Draft {
        match self {
            Self::Lead(..) => Draft::Lead,
            Self::Task(..) => Draft::Task,
        }
    }

    fn label(&self) -> String {
        match self {
            Self::Lead(space, project) => format!("the lead of {space} / {project}"),
            Self::Task(space, task) => format!("{space} / {task}"),
        }
    }
}

/// Whether an Enter gesture submits the draft. The field inserts Shift+Enter.
#[must_use]
pub fn sends_on_enter(command: bool, shift: bool) -> bool {
    command || !shift
}

/// One optimistic message, held or being delivered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outgoing {
    /// Local identity until the hub supplies an event ID.
    pub id: u64,
    /// The selected recipient.
    pub destination: Destination,
    /// The message text delivered to the hub, with any reply quote prefixed.
    pub text: String,
    /// The images selected for this submission.
    pub images: Vec<ImageAttachment>,
    /// When the owner submitted it.
    pub at: Timestamp,
    /// The tasks its `@agent` mentions start, delivered instead of the
    /// message when not empty.
    pub dispatch: Vec<NewTaskSpec>,
    /// The draft's picks when it was submitted.
    pub(crate) picks: Vec<Pick>,
    /// The composer text as typed, before prefixing any reply quote.
    pub(crate) draft_text: String,
    /// The reply quote attached to this submission, if any.
    pub(crate) reply: Option<ReplyQuote>,
}

impl Outgoing {
    /// Delivers the snapshot to its original recipient.
    ///
    /// # Errors
    ///
    /// Returns any failure reported by the client or hub.
    pub async fn deliver(&self, core: &ClientCore) -> Result<Sent, ClientError> {
        match &self.destination {
            Destination::Lead(space, project) => {
                core.send_with_images(Some(space), Some(project), &self.text, self.images.clone())
                    .await
            }
            Destination::Task(space, task) => {
                core.send_to_task(Some(space), &task.to_string(), &self.text)
                    .await
            }
        }
    }
}

impl Outgoing {
    /// Starts the tasks its mentions dispatch, in its destination's space.
    ///
    /// It stops at the first failure and returns it with the tasks started
    /// before it, which stay started.
    pub async fn dispatch(&self, core: &ClientCore) -> (Vec<Task>, Result<(), ClientError>) {
        let space = match &self.destination {
            Destination::Lead(space, _) | Destination::Task(space, _) => space,
        };
        let mut started = Vec::with_capacity(self.dispatch.len());
        for spec in &self.dispatch {
            match core.create_task(Some(space), spec.clone()).await {
                Ok(task) => started.push(task),
                Err(error) => return (started, Err(error)),
            }
        }
        (started, Ok(()))
    }
}

/// Work requested by one press of Send.
#[derive(Debug, Default)]
pub struct SendRequest {
    /// A previous held message flushed by this press.
    pub flushed: Option<Outgoing>,
    /// The new message to deliver now, if the hold is disabled.
    pub immediate: Option<Outgoing>,
    /// The new message whose countdown should start.
    pub held: Option<u64>,
}

#[derive(Debug, Default)]
struct DraftState {
    text: String,
    images: Vec<ImageAttachment>,
    loading_images: usize,
    error: Option<String>,
    /// Agents picked from the `@` popover whose chip is still whole in `text`.
    picks: Vec<Pick>,
    /// The conversation message this draft is replying to, if any.
    reply: Option<ReplyQuote>,
}

impl DraftState {
    /// Sets the text, keeping the picks whose chip the edit left whole.
    fn replace(&mut self, text: &str) {
        remap_picks(&self.text, text, &mut self.picks);
        text.clone_into(&mut self.text);
    }

    fn add_pick(&mut self, pick: Pick) {
        if is_chip(&self.text, &pick) {
            self.picks.retain(|other| other.at != pick.at);
            self.picks.push(pick);
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct Composer {
    drafts: HashMap<Destination, DraftState>,
    held: Option<(Outgoing, u8)>,
    sending: Vec<Outgoing>,
    next_id: u64,
}

impl Composer {
    fn start(&mut self, send: Outgoing) -> Outgoing {
        self.sending.push(send.clone());
        send
    }
}

impl AppState {
    /// The text currently in the composer.
    #[must_use]
    pub fn draft(&self, destination: &Destination) -> &str {
        self.composer
            .drafts
            .get(destination)
            .map_or("", |draft| draft.text.as_str())
    }

    /// The images in this destination's draft.
    #[must_use]
    pub fn draft_images(&self, destination: &Destination) -> &[ImageAttachment] {
        self.composer
            .drafts
            .get(destination)
            .map_or(&[], |draft| &draft.images)
    }

    /// Records an image selection in progress for this conversation.
    pub fn loading_images(&mut self, destination: &Destination) {
        self.composer
            .drafts
            .entry(destination.clone())
            .or_default()
            .loading_images += 1;
    }

    /// Whether images are being prepared for this conversation.
    #[must_use]
    pub fn is_loading_images(&self, destination: &Destination) -> bool {
        self.composer
            .drafts
            .get(destination)
            .is_some_and(|draft| draft.loading_images > 0)
    }

    /// Completes one image selection, including cancellation or validation errors.
    pub fn attach_images(
        &mut self,
        destination: &Destination,
        images: Result<Vec<ImageAttachment>, String>,
    ) {
        let draft = self.composer.drafts.entry(destination.clone()).or_default();
        draft.loading_images = draft.loading_images.saturating_sub(1);
        draft.error = match images.and_then(|images| {
            let mut combined = draft.images.clone();
            for image in images {
                if !combined.contains(&image) {
                    combined.push(image);
                }
            }
            check_image_budget(&combined)?;
            Ok(combined)
        }) {
            Ok(images) => {
                draft.images = images;
                None
            }
            Err(error) => Some(error),
        };
    }

    /// Removes a selected image from this destination's draft.
    pub fn remove_image(&mut self, destination: &Destination, image: &ImageAttachment) {
        if let Some(draft) = self.composer.drafts.get_mut(destination) {
            draft.images.retain(|selected| selected != image);
            draft.error = None;
        }
    }

    /// Records edits without altering the snapshot of a submitted message.
    pub fn edit_draft(&mut self, destination: &Destination, text: &str) {
        if self.draft(destination) != text {
            let draft = self.composer.drafts.entry(destination.clone()).or_default();
            draft.replace(text);
            draft.error = None;
        }
    }

    /// Records that `agent` was picked from the `@` popover into its chip at
    /// byte `at` of the draft, so that chip dispatches. Typed `@Name` text,
    /// even a second `@Name` of a picked agent, never does.
    pub fn pick_agent(&mut self, destination: &Destination, agent: &str, at: usize) {
        self.composer
            .drafts
            .entry(destination.clone())
            .or_default()
            .add_pick(Pick {
                agent: agent.to_owned(),
                at,
                key: ClientCore::request_id(),
            });
    }

    /// The agents picked into this destination's draft, in chip order.
    #[must_use]
    pub fn picked_agents(&self, destination: &Destination) -> Vec<&str> {
        let mut picks: Vec<&Pick> = self.draft_picks(destination).iter().collect();
        picks.sort_by_key(|pick| pick.at);
        picks.into_iter().map(|pick| pick.agent.as_str()).collect()
    }

    pub(crate) fn draft_picks(&self, destination: &Destination) -> &[Pick] {
        self.composer
            .drafts
            .get(destination)
            .map_or(&[], |draft| &draft.picks)
    }

    /// Carries the text, images, and reply target typed for `from` over to `to`, so
    /// choosing another recipient keeps what you were writing.
    pub fn move_draft(&mut self, from: &Destination, to: &Destination) {
        if from == to {
            return;
        }
        let Some(draft) = self.composer.drafts.get_mut(from) else {
            return;
        };
        let text = std::mem::take(&mut draft.text);
        let images = std::mem::take(&mut draft.images);
        let picks = std::mem::take(&mut draft.picks);
        let reply = draft.reply.take();
        if !text.trim().is_empty() {
            self.preserve_draft(to, &text, picks);
        }
        if !images.is_empty() {
            self.restore_images(to, images);
        }
        if let Some(reply) = reply {
            self.composer.drafts.entry(to.clone()).or_default().reply = Some(reply);
        }
    }

    /// The message this destination's draft is replying to, if any.
    #[must_use]
    pub fn draft_reply(&self, destination: &Destination) -> Option<&ReplyQuote> {
        self.composer.drafts.get(destination)?.reply.as_ref()
    }

    /// Attaches a quoted message as the reply chip for `destination` without
    /// altering any text already typed in the composer.
    pub fn reply_to_message(&mut self, destination: &Destination, reply: ReplyQuote) {
        let draft = self.composer.drafts.entry(destination.clone()).or_default();
        draft.reply = Some(reply);
        draft.error = None;
    }

    /// Clears any attached reply quote on `destination`. Returns `true` when
    /// a reply quote was present and removed.
    pub fn clear_reply(&mut self, destination: &Destination) -> bool {
        let Some(draft) = self.composer.drafts.get_mut(destination) else {
            return false;
        };
        if draft.reply.take().is_some() {
            draft.error = None;
            true
        } else {
            false
        }
    }

    /// Adds a reference to the end of the draft, on its own paragraph.
    pub fn quote_into_draft(&mut self, destination: &Destination, reference: &str) {
        let draft = self.draft(destination).trim_end();
        let draft = if draft.is_empty() {
            reference.to_owned()
        } else {
            format!("{draft}\n\n{reference}")
        };
        self.edit_draft(destination, &format!("{draft}\n"));
    }

    /// The failure associated with the draft, if any.
    #[must_use]
    pub fn send_error(&self, destination: &Destination) -> Option<&str> {
        self.composer.drafts.get(destination)?.error.as_deref()
    }

    /// The hold countdown for this composer.
    #[must_use]
    pub fn held_seconds(&self, destination: &Destination) -> Option<u8> {
        self.composer
            .held
            .as_ref()
            .and_then(|(send, seconds)| (&send.destination == destination).then_some(*seconds))
    }

    /// Whether a delivery to this composer is in progress.
    #[must_use]
    pub fn is_sending(&self, destination: &Destination) -> bool {
        self.composer
            .sending
            .iter()
            .any(|send| &send.destination == destination)
    }

    /// Whether this composer's recipient may change: not while a send is held
    /// or delivering, nor while images are loading, since those stay with the
    /// recipient they started for.
    #[must_use]
    pub fn can_retarget(&self, destination: &Destination) -> bool {
        !self.is_loading_images(destination)
            && !self.is_sending(destination)
            && self.held_seconds(destination).is_none()
    }

    /// Whether another submission is possible.
    #[must_use]
    pub fn is_send_enabled(&self, destination: &Destination) -> bool {
        (!self.draft(destination).trim().is_empty() || !self.draft_images(destination).is_empty())
            && !self.is_loading_images(destination)
            && (!self.is_sending(destination) || self.held_seconds(destination).is_some())
    }

    /// Takes a nonempty draft, flushing any previous hold first.
    pub fn request_send(&mut self, destination: Destination, at: Timestamp) -> SendRequest {
        let archived = match &destination {
            Destination::Lead(space, project) => self.is_archived(space, project),
            Destination::Task(space, task) => self.task_is_archived(space, *task),
        };
        if archived || !self.is_send_enabled(&destination) {
            return SendRequest::default();
        }
        let draft = self.composer.drafts.entry(destination.clone()).or_default();
        draft.error = None;
        let draft_text = draft.text.clone();
        let images = draft.images.clone();
        let picks = draft.picks.clone();
        let reply = draft.reply.clone();
        let text = reply.as_ref().map_or_else(
            || draft_text.clone(),
            |quote| quote.format_message(&draft_text),
        );
        let when = crate::When {
            now: at,
            offset_minutes: 0,
        };
        let dispatch = self.dispatch_specs(&destination, &draft_text, &when);
        // shortcut: create_task carries no images; pass them once NewTaskSpec can.
        if !dispatch.is_empty() && !images.is_empty() {
            self.fail_send(
                &destination,
                "A task for a picked @agent can't take images yet. Remove the images or the @agent, then send again.".to_owned(),
            );
            return SendRequest::default();
        }
        let flushed = self
            .composer
            .held
            .take()
            .map(|(send, _)| self.composer.start(send));
        let mut request = SendRequest {
            flushed,
            ..SendRequest::default()
        };
        // A second Enter on the same draft expedites it. Edited text or reply starts a new hold.
        if request.flushed.as_ref().is_some_and(|send| {
            send.destination == destination
                && send.draft_text == draft_text
                && send.reply == reply
                && send.images == images
                && send
                    .dispatch
                    .iter()
                    .map(|spec| &spec.request_id)
                    .eq(dispatch.iter().map(|spec| &spec.request_id))
        }) {
            return request;
        }
        self.composer.next_id += 1;
        let send = Outgoing {
            id: self.composer.next_id,
            destination,
            text,
            images,
            at,
            dispatch,
            picks,
            draft_text,
            reply,
        };
        if self.hold_messages() {
            request.held = Some(send.id);
            self.composer.held = Some((send, SEND_HOLD_SECONDS));
        } else {
            request.immediate = Some(self.composer.start(send));
        }
        request
    }

    /// Advances the matching hold by one second and releases it on expiry.
    /// A timer for a flushed or undone send has no effect.
    pub fn tick_send(&mut self, id: u64) -> Option<Outgoing> {
        let (send, seconds) = self.composer.held.as_mut()?;
        if send.id != id {
            return None;
        }
        *seconds -= 1;
        if *seconds > 0 {
            return None;
        }
        self.composer
            .held
            .take()
            .map(|(send, _)| self.composer.start(send))
    }

    /// Cancels the visible held message and restores its text without losing later edits.
    pub fn undo_send(&mut self, destination: &Destination) -> bool {
        if self.held_seconds(destination).is_none() {
            return false;
        }
        if let Some((send, _)) = self.composer.held.take() {
            self.preserve_draft(destination, &send.draft_text, send.picks);
            self.restore_images(destination, send.images);
            if let Some(reply) = send.reply {
                self.restore_reply(destination, reply);
            }
        }
        true
    }

    fn restore_reply(&mut self, destination: &Destination, reply: ReplyQuote) {
        self.composer
            .drafts
            .entry(destination.clone())
            .or_default()
            .reply
            .get_or_insert(reply);
    }

    fn restore_images(&mut self, destination: &Destination, images: Vec<ImageAttachment>) {
        let draft = self.composer.drafts.entry(destination.clone()).or_default();
        let mut restored = images;
        for image in std::mem::take(&mut draft.images) {
            if !restored.contains(&image) {
                restored.push(image);
            }
        }
        draft.images = restored;
    }

    /// Puts `text` back above the draft, with `picks`, its chips' picks.
    fn preserve_draft(&mut self, destination: &Destination, text: &str, picks: Vec<Pick>) {
        let draft = self.composer.drafts.entry(destination.clone()).or_default();
        if draft.text.trim().is_empty() {
            draft.picks.clear();
            text.clone_into(&mut draft.text);
        } else if draft.text != text {
            for pick in &mut draft.picks {
                pick.at += text.len() + 2;
            }
            draft.text = format!("{text}\n\n{}", draft.text);
        }
        for pick in picks {
            draft.add_pick(pick);
        }
    }

    /// Whether a newly received owner event may be the copy of a send still in flight.
    ///
    /// History has no client message ID. Keep the optimistic row during this short overlap,
    /// then reconcile by the event ID from the acknowledgement.
    #[must_use]
    pub fn has_optimistic_copy(
        &self,
        destination: &Destination,
        text: &str,
        images: &[ImageAttachment],
        at: Timestamp,
    ) -> bool {
        self.composer.sending.iter().any(|send| {
            &send.destination == destination
                && send.text == text
                && send.images == images
                && at >= send.at
        })
    }

    /// Reports when the requested message starts going to its recipient.
    pub fn sending(&mut self, send: &Outgoing) {
        if !send.dispatch.is_empty() {
            let who: Vec<String> = send
                .dispatch
                .iter()
                .map(|spec| format!("@{}", spec.agent))
                .collect();
            self.report(Activity::Working(format!(
                "Starting a task for {}…",
                who.join(" and ")
            )));
            return;
        }
        self.report(Activity::Working(format!(
            "Sending to {}…",
            send.destination.label()
        )));
    }

    /// The local messages that have yet to be confirmed by the hub. A
    /// dispatch never shows in the thread, so it is left out.
    pub fn outgoing(&self) -> impl Iterator<Item = &Outgoing> {
        self.composer
            .sending
            .iter()
            .chain(self.composer.held.iter().map(|(send, _)| send))
            .filter(|send| send.dispatch.is_empty())
    }

    /// Settles a dispatch: the draft clears once all its tasks started.
    /// After a failure it comes back without the agents that did start, so
    /// sending again starts only the rest.
    pub fn finish_dispatch(
        &mut self,
        send: Outgoing,
        started: &[Task],
        result: Result<(), ClientError>,
    ) {
        self.composer
            .sending
            .retain(|pending| pending.id != send.id);
        let destination = &send.destination;
        let done: Vec<&str> = send
            .dispatch
            .iter()
            .take(started.len())
            .map(|spec| spec.agent.as_str())
            .collect();
        let started = started
            .iter()
            .zip(&done)
            .map(|(task, agent)| format!("{} for @{agent}", task.id))
            .collect::<Vec<_>>()
            .join(", ");
        let started_pick = |pick: &Pick| done.contains(&pick.agent.as_str());
        let draft = self.composer.drafts.entry(destination.clone()).or_default();
        // Only this submission's picks: the same agent picked since stays picked.
        draft.picks.retain(|pick| {
            !(started_pick(pick) && send.picks.iter().any(|own| own.key == pick.key))
        });
        match result {
            Ok(()) => {
                if draft.text == send.draft_text {
                    draft.replace("");
                }
                if draft.reply == send.reply {
                    draft.reply = None;
                }
                self.report(Activity::Done(format!("Started {started}.")));
            }
            Err(error) => {
                let (rest, picks) = drop_picks(&send.draft_text, &send.picks, started_pick);
                if draft.text == send.draft_text {
                    draft.text = rest;
                    draft.picks = picks;
                } else {
                    self.preserve_draft(destination, &rest, picks);
                }
                if let Some(reply) = send.reply {
                    self.restore_reply(destination, reply);
                }
                let why = if done.is_empty() {
                    describe(&error)
                } else {
                    let left: Vec<String> = send.dispatch[done.len()..]
                        .iter()
                        .map(|spec| format!("@{}", spec.agent))
                        .collect();
                    format!(
                        "Started {started}. {} did not start: {}. Send again to start only {}.",
                        left[0],
                        describe(&error),
                        left.join(" and ")
                    )
                };
                self.fail_send(destination, why);
            }
        }
    }

    /// Shows a submission failure beside the draft and in the status line.
    fn fail_send(&mut self, destination: &Destination, why: String) {
        self.composer
            .drafts
            .entry(destination.clone())
            .or_default()
            .error = Some(why.clone());
        self.report(Activity::Failed(why));
    }

    /// Reconciles the optimistic row with the accepted event or keeps the draft and error.
    pub fn finish_send(&mut self, send: Outgoing, result: Result<Sent, ClientError>) {
        self.composer
            .sending
            .retain(|pending| pending.id != send.id);
        let destination = &send.destination;
        let label = send.destination.label();
        match result {
            Ok(sent) => {
                let same_draft_has_newer_send = self
                    .outgoing()
                    .any(|other| other.destination == *destination && other.id > send.id);
                if !same_draft_has_newer_send
                    && let Some(draft) = self.composer.drafts.get_mut(destination)
                {
                    if draft.text == send.draft_text {
                        draft.replace("");
                    }
                    if draft.reply == send.reply {
                        draft.reply = None;
                    }
                    for image in &send.images {
                        if let Some(index) = draft
                            .images
                            .iter()
                            .position(|draft_image| draft_image == image)
                        {
                            draft.images.remove(index);
                        }
                    }
                }
                match send.destination {
                    Destination::Lead(space, project) => {
                        self.sent_with_images(
                            &space,
                            &project,
                            &send.text,
                            sent.accepted.event_id,
                            send.at,
                            send.images,
                        );
                    }
                    Destination::Task(space, task) => {
                        self.sent_to_task(
                            &space,
                            task,
                            &send.text,
                            sent.accepted.event_id,
                            send.at,
                        );
                    }
                }
                self.report(Activity::Done(format!("Sent to {label}.")));
            }
            Err(error) => {
                let why = describe(&error);
                self.preserve_draft(destination, &send.draft_text, send.picks);
                self.restore_images(destination, send.images);
                if let Some(reply) = send.reply {
                    self.restore_reply(destination, reply);
                }
                self.fail_send(destination, why);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reply_quote_excerpt_normalizes_whitespace_truncates_utf8_and_strips_nested_quote() {
        let multi = ReplyQuote::new("Lead", "14:20", "  First   line\n\tSecond\n\nThird  ");
        assert_eq!(multi.excerpt(), "First line Second Third");

        let long = ReplyQuote::new("Lead", "14:20", "é".repeat(REPLY_EXCERPT_CHARS + 15));
        let excerpt = long.excerpt();
        assert_eq!(excerpt.chars().count(), REPLY_EXCERPT_CHARS + 1);
        assert!(excerpt.ends_with('…'));

        let nested = ReplyQuote::new(
            "You",
            "14:21",
            "> **Lead** · 14:20\n> Earlier message\n\nActual reply text",
        );
        assert_eq!(nested.excerpt(), "Actual reply text");

        let quote_only = ReplyQuote::new("Lead", "14:20", "> Quoted only line");
        assert_eq!(quote_only.excerpt(), "> Quoted only line");
    }

    #[test]
    fn reply_quote_format_message_handles_multiline_truncation_and_code_fences() {
        let short = ReplyQuote::new("Lead", "14:20", "Line one\n\nLine two");
        assert_eq!(
            short.format_message("Sounds good."),
            "> **Lead** · 14:20\n> Line one\n>\n> Line two\n\nSounds good."
        );

        let no_time = ReplyQuote::new("You", "", "Quick note");
        assert_eq!(
            no_time.format_message("Following up"),
            "> **You**\n> Quick note\n\nFollowing up"
        );

        let image_only = ReplyQuote::new("Lead", "09:15", "Share a screenshot?");
        assert_eq!(
            image_only.format_message("   "),
            "> **Lead** · 09:15\n> Share a screenshot?"
        );

        let nested = ReplyQuote::new(
            "You",
            "14:22",
            "> **Lead** · 14:20\n> Ship PR #800?\n\nYes, ship it.",
        );
        assert_eq!(
            nested.format_message("Wait 5 minutes."),
            "> **You** · 14:22\n> Yes, ship it.\n\nWait 5 minutes."
        );

        // Long fenced code block truncated mid-fence must close its fence so
        // prose::markdown_source_for still linkifies references in the reply body.
        let fenced = ReplyQuote::new(
            "Lead",
            "14:25",
            "```rust\nlet a = 1;\nlet b = 2;\nlet c = 3;\nlet d = 4;\nlet e = 5;\nlet f = 6;\nlet g = 7;\n```",
        );
        let formatted = fenced.format_message("Look at T-0780 please.");
        assert!(
            formatted.contains("> ```\n> …\n\nLook at T-0780 please."),
            "truncated code fence must be closed cleanly before ellipsis and reply body: {formatted}"
        );
        let rendered = crate::prose::markdown_source(&formatted);
        assert!(
            rendered.contains("[T-0780](threadlane:T-0780)"),
            "reply body references must stay outside the quoted code fence: {rendered}"
        );

        // Code block closing on the last included line must not have `…` glued onto the fence.
        let closing_on_limit = ReplyQuote::new(
            "Lead",
            "14:26",
            "intro\n```rust\nlet a = 1;\nlet b = 2;\nlet c = 3;\n```\nafterwards",
        );
        let formatted_closing = closing_on_limit.format_message("Check T-0780.");
        assert!(
            formatted_closing.contains("> ```\n> …\n\nCheck T-0780."),
            "closing fence on line cap must remain intact: {formatted_closing}"
        );
        assert!(
            crate::prose::markdown_source(&formatted_closing)
                .contains("[T-0780](threadlane:T-0780)")
        );

        // Long single line truncates safely on a UTF-8 char boundary.
        let long_line = ReplyQuote::new("Lead", "14:30", "🚀".repeat(REPLY_QUOTE_CHARS + 20));
        let formatted = long_line.format_message("Got it");
        assert!(formatted.contains("…\n\nGot it"));
    }
}
