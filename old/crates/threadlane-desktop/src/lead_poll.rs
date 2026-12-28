//! Keeps at most one lead status read in flight, for the open conversation.

pub(crate) struct LeadPollSlot<T> {
    next: u64,
    current: Option<LeadPoll<T>>,
}

struct LeadPoll<T> {
    id: u64,
    space: String,
    project: String,
    request: T,
}

impl<T> Default for LeadPollSlot<T> {
    fn default() -> Self {
        Self {
            next: 0,
            current: None,
        }
    }
}

impl<T> LeadPollSlot<T> {
    /// Reserves the slot for a read of `project` in `space`. None while a
    /// read of that conversation is still in flight. A read of another
    /// conversation gives up the slot, and its request is returned so the
    /// caller can cancel it.
    pub(crate) fn begin(&mut self, space: &str, project: &str) -> Option<(u64, Option<T>)> {
        if self
            .current
            .as_ref()
            .is_some_and(|poll| poll.space == space && poll.project == project)
        {
            return None;
        }
        let old = self.current.take().map(|poll| poll.request);
        self.next = self.next.wrapping_add(1);
        Some((self.next, old))
    }

    /// Holds the request started for the reservation `id`.
    pub(crate) fn hold(&mut self, id: u64, space: &str, project: &str, request: T) {
        if id == self.next {
            self.current = Some(LeadPoll {
                id,
                space: space.to_owned(),
                project: project.to_owned(),
                request,
            });
        }
    }

    /// Frees the slot when the read `id` completes; a read that was
    /// replaced leaves its replacement's slot alone.
    pub(crate) fn finish(&mut self, id: u64) {
        if self.current.as_ref().is_some_and(|poll| poll.id == id) {
            self.current = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::LeadPollSlot;

    #[test]
    fn one_read_per_conversation_and_navigation_replaces_it() {
        let mut slot = LeadPollSlot::default();
        let (first, old) = slot.begin("work", "api").unwrap();
        assert!(old.is_none());
        slot.hold(first, "work", "api", "api read");
        assert!(slot.begin("work", "api").is_none(), "still in flight");

        // Opening another conversation hands back the old read to cancel.
        let (second, old) = slot.begin("work", "web").unwrap();
        assert_eq!(old, Some("api read"));
        slot.hold(second, "work", "web", "web read");

        // The old read completing does not free its replacement's slot.
        slot.finish(first);
        assert!(slot.begin("work", "web").is_none());

        slot.finish(second);
        assert!(slot.begin("work", "web").is_some());
    }
}
