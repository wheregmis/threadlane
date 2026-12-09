//! The reply a lead run is writing, streamed to live followers (#860).
//!
//! Text deltas are coalesced so a follower gets the text so far at most
//! about [`DRAFT_INTERVAL`] apart, not once per token. Nothing here is
//! journaled: the finished reply still reaches the outbox when the run ends.

use threadlane_core::model::Urgency;
use tokio::time::Instant;

/// The least time between two drafts sent: about 16 a second, so the client
/// does not reparse its markdown per token.
pub(crate) const DRAFT_INTERVAL: std::time::Duration = std::time::Duration::from_millis(60);

/// The longest a draft may take to reach the hub before it counts as lost
/// and newer text may go instead. Drafts never hold up the run: this only
/// bounds how long one stalled send keeps the next from starting.
pub(crate) const DRAFT_SEND_LIMIT: std::time::Duration = std::time::Duration::from_secs(2);

/// A draft as shown: its text, and its urgency once known.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Shown {
    pub(crate) text: String,
    /// `None` while a `send_message` call has not written its urgency yet.
    pub(crate) urgency: Option<Urgency>,
}

/// The draft as written so far and as last sent.
#[derive(Debug, Default)]
pub(crate) struct ReplyDraft {
    now: Shown,
    sent: Shown,
    /// What followers are known to have: `sent` before the last attempt,
    /// restored when that attempt fails so it is sent again.
    delivered: Shown,
    /// The text is a finished block; the next delta starts a new one.
    closed: bool,
    /// The reply was sent with `send_message`: its text stays as the draft
    /// until the turn ends, whatever the run writes after it.
    sealed: bool,
    last_sent: Option<Instant>,
}

impl ReplyDraft {
    /// A piece of text being written. Plain text is a normal reply.
    pub(crate) fn delta(&mut self, piece: &str) {
        if self.sealed {
            return;
        }
        if self.closed {
            self.now.text.clear();
            self.closed = false;
        }
        self.now.text.push_str(piece);
        self.now.urgency = Some(Urgency::Normal);
    }

    /// A finished text block: it replaces what the deltas built.
    pub(crate) fn block(&mut self, text: &str) {
        if self.sealed {
            return;
        }
        text.clone_into(&mut self.now.text);
        self.now.urgency = Some(Urgency::Normal);
        self.closed = true;
    }

    /// The text written so far was narration before a tool call, not the
    /// reply: withdraw it.
    pub(crate) fn withdraw(&mut self) {
        if self.sealed {
            return;
        }
        self.now.text.clear();
        self.closed = false;
    }

    /// The text of the `send_message` call being written, in full so far,
    /// and its urgency once written: it replaces any narration before it.
    pub(crate) fn reply(&mut self, text: &str, urgency: Option<Urgency>) {
        if self.sealed {
            return;
        }
        text.clone_into(&mut self.now.text);
        self.now.urgency = urgency;
        // A text block after the call is not part of it.
        self.closed = true;
    }

    /// The `send_message` call was made with `text`: that is the reply, and
    /// it stays shown until the message arrives or a new turn writes the
    /// next one.
    pub(crate) fn sent(&mut self, text: &str, urgency: Option<Urgency>) {
        if self.sealed {
            return;
        }
        text.clone_into(&mut self.now.text);
        self.now.urgency = urgency;
        self.sealed = true;
    }

    /// The run took a follow-up as a new turn: its reply is a new draft.
    /// What was shown stays until the new reply's first text replaces it,
    /// so a reply sent but not yet delivered does not blink out.
    pub(crate) fn new_turn(&mut self) {
        self.sealed = false;
        self.closed = true;
    }

    /// Whether the followers have not seen the draft as it stands.
    pub(crate) fn pending(&self) -> bool {
        self.now != self.sent
    }

    /// When the pending text may be sent: now, or [`DRAFT_INTERVAL`] after
    /// the last send.
    pub(crate) fn due(&self, now: Instant) -> Instant {
        self.last_sent
            .map_or(now, |sent| (sent + DRAFT_INTERVAL).max(now))
    }

    /// The last send failed: keep its text pending, to send again when due.
    pub(crate) fn failed(&mut self) {
        self.sent.clone_from(&self.delivered);
    }

    /// The last send reached the hub.
    pub(crate) fn delivered(&mut self) {
        self.delivered.clone_from(&self.sent);
    }

    /// The draft to send now, if there is anything new; marks it sent.
    pub(crate) fn take(&mut self, now: Instant) -> Option<Shown> {
        if !self.pending() {
            return None;
        }
        self.sent.clone_from(&self.now);
        self.last_sent = Some(now);
        Some(self.sent.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deltas_build_the_text_and_a_block_replaces_it() {
        let now = Instant::now();
        let mut draft = ReplyDraft::default();
        assert_eq!(draft.take(now), None, "nothing written");
        draft.delta("Hel");
        draft.delta("lo");
        assert_eq!(draft.due(now), now);
        assert_eq!(
            draft.take(now).map(|shown| shown.text).as_deref(),
            Some("Hello")
        );
        assert_eq!(draft.take(now), None, "already sent");
        draft.delta(" there");
        assert_eq!(draft.due(now), now + DRAFT_INTERVAL, "coalesced");
        draft.block("Hello there.");
        assert_eq!(
            draft.take(now).map(|shown| shown.text).as_deref(),
            Some("Hello there.")
        );
        // The next block starts afresh.
        draft.delta("Next");
        assert_eq!(
            draft.take(now).map(|shown| shown.text).as_deref(),
            Some("Next")
        );
    }

    #[test]
    fn withdrawing_sends_an_empty_draft_once() {
        let now = Instant::now();
        let mut draft = ReplyDraft::default();
        draft.withdraw();
        assert_eq!(draft.take(now), None, "nothing was shown");
        draft.delta("Let me check.");
        draft.take(now);
        draft.withdraw();
        assert_eq!(draft.take(now).map(|shown| shown.text).as_deref(), Some(""));
        assert_eq!(draft.take(now), None);
        draft.delta("The answer");
        assert_eq!(
            draft.take(now).map(|shown| shown.text).as_deref(),
            Some("The answer")
        );
    }

    #[test]
    fn a_failed_withdrawal_stays_pending() {
        let now = Instant::now();
        let mut draft = ReplyDraft::default();
        draft.delta("Let me check.");
        draft.take(now);
        draft.delivered();
        draft.withdraw();
        assert_eq!(draft.take(now).map(|shown| shown.text).as_deref(), Some(""));
        draft.failed();
        assert!(draft.pending(), "sent again");
        assert_eq!(draft.take(now).map(|shown| shown.text).as_deref(), Some(""));
        draft.delivered();
        assert!(!draft.pending());
    }

    #[test]
    fn a_sent_reply_replaces_narration_and_stays() {
        let now = Instant::now();
        let mut draft = ReplyDraft::default();
        draft.delta("Let me check.");
        draft.reply("The ans", None);
        assert_eq!(
            draft.take(now).map(|shown| shown.text).as_deref(),
            Some("The ans")
        );
        draft.reply("The answer is 4.", None);
        draft.sent("The answer is 4.", Some(Urgency::Normal));
        assert_eq!(
            draft.take(now).map(|shown| shown.text).as_deref(),
            Some("The answer is 4.")
        );
        // Whatever the run writes after the call is not the reply.
        draft.delta("Done.");
        draft.block("Done.");
        draft.withdraw();
        assert!(!draft.pending());
    }

    #[test]
    fn the_urgency_shown_follows_the_call() {
        let now = Instant::now();
        let mut draft = ReplyDraft::default();
        draft.delta("Hi");
        assert_eq!(draft.take(now).unwrap().urgency, Some(Urgency::Normal));
        draft.reply("Later", None);
        assert_eq!(draft.take(now).unwrap().urgency, None, "not written yet");
        draft.reply("Later", Some(Urgency::Low));
        assert!(draft.pending(), "the urgency alone is news");
        assert_eq!(draft.take(now).unwrap().urgency, Some(Urgency::Low));
    }

    #[test]
    fn a_new_turn_streams_its_own_reply() {
        let now = Instant::now();
        let mut draft = ReplyDraft::default();
        draft.reply("First.", None);
        draft.sent("First.", Some(Urgency::Normal));
        draft.take(now);
        draft.delta("ignored");
        assert!(!draft.pending(), "sealed");
        draft.new_turn();
        assert!(!draft.pending(), "the first reply stays until replaced");
        draft.delta("Sec");
        assert_eq!(
            draft.take(now).map(|shown| shown.text).as_deref(),
            Some("Sec")
        );
        draft.reply("Second.", None);
        draft.sent("Second.", Some(Urgency::Normal));
        assert_eq!(
            draft.take(now).map(|shown| shown.text).as_deref(),
            Some("Second.")
        );
    }
}
