//! A machine-wide pool of task slots shared by several runners
//! (docs/one-hub-per-machine.md §2.7).
//!
//! The service on the primary runs one embedded runner per space. Without a
//! pool each runner would run its own `max_parallel` tasks, so the computer
//! would run that many per space. With one, every runner draws its task lanes
//! from the same slots. Lead lanes take no slot: each runner keeps its lead
//! slots (`LEAD_SLOTS`), so a message to a lead never waits behind another
//! space's tasks.
//!
//! Slots go to the runner holding the fewest of those that want one, so one
//! busy space can't keep the others out: when a slot frees, a runner that
//! holds more than another waiting runner leaves it to that one.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

use tokio::sync::Notify;

/// Task slots shared by every runner that joins.
#[derive(Debug, Clone)]
pub struct SlotPool {
    shared: Arc<Shared>,
}

#[derive(Debug)]
struct Shared {
    state: Mutex<State>,
    freed: Notify,
}

#[derive(Debug, Default)]
struct State {
    free: usize,
    next_member: u64,
    held: BTreeMap<u64, usize>,
    wanting: BTreeSet<u64>,
}

impl SlotPool {
    /// A pool of `slots` task slots.
    #[must_use]
    pub fn new(slots: usize) -> Self {
        Self {
            shared: Arc::new(Shared {
                state: Mutex::new(State {
                    free: slots,
                    ..State::default()
                }),
                freed: Notify::new(),
            }),
        }
    }

    /// Slots no runner holds now.
    #[must_use]
    pub fn free(&self) -> usize {
        self.shared.lock().free
    }

    /// A new member, for one runner.
    #[must_use]
    pub fn join(&self) -> SlotMember {
        let mut state = self.shared.lock();
        let id = state.next_member;
        state.next_member += 1;
        state.held.insert(id, 0);
        SlotMember {
            shared: Arc::clone(&self.shared),
            id,
        }
    }
}

impl Shared {
    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().expect("slot pool lock poisoned")
    }
}

/// One runner's membership in a [`SlotPool`].
#[derive(Debug)]
pub struct SlotMember {
    shared: Arc<Shared>,
    id: u64,
}

impl SlotMember {
    /// Takes a slot if one is free and no runner that wants one holds fewer.
    /// Otherwise records that this runner wants one and returns `None`.
    #[must_use]
    pub fn try_take(&self) -> Option<Slot> {
        let mut state = self.shared.lock();
        let mine = state.held.get(&self.id).copied().unwrap_or_default();
        let behind = state
            .wanting
            .iter()
            .filter(|other| **other != self.id)
            .filter(|other| state.held.get(other).copied().unwrap_or_default() < mine)
            .count();
        if state.free == 0 || behind >= state.free {
            state.wanting.insert(self.id);
            return None;
        }
        state.free -= 1;
        *state.held.entry(self.id).or_default() += 1;
        state.wanting.remove(&self.id);
        Some(Slot {
            shared: Arc::clone(&self.shared),
            member: self.id,
        })
    }

    /// Records that this runner found no more work, so slots aren't kept
    /// back for it.
    pub fn satisfied(&self) {
        let removed = self.shared.lock().wanting.remove(&self.id);
        if removed {
            // A slot held back for this runner can go to another now.
            self.shared.freed.notify_waiters();
        }
    }

    /// Completes when a slot is freed or a waiting runner gives up its turn.
    pub async fn freed(&self) {
        self.shared.freed.notified().await;
    }
}

impl Drop for SlotMember {
    fn drop(&mut self) {
        let mut state = self.shared.lock();
        state.wanting.remove(&self.id);
        state.held.remove(&self.id);
        drop(state);
        self.shared.freed.notify_waiters();
    }
}

/// A task slot, held for as long as its lane runs.
#[derive(Debug)]
pub struct Slot {
    shared: Arc<Shared>,
    member: u64,
}

impl Drop for Slot {
    fn drop(&mut self) {
        let mut state = self.shared.lock();
        state.free += 1;
        if let Some(held) = state.held.get_mut(&self.member) {
            *held = held.saturating_sub(1);
        }
        // Only a runner that was refused a slot waits for one. Waking the
        // others when nobody wants it makes idle runners take the slot in
        // turn, each finding no work and waking the next, forever.
        let wanted = !state.wanting.is_empty();
        drop(state);
        if wanted {
            self.shared.freed.notify_waiters();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slots_are_shared_and_return_when_dropped() {
        let pool = SlotPool::new(2);
        let a = pool.join();
        let b = pool.join();
        let first = a.try_take().unwrap();
        let second = b.try_take().unwrap();
        assert!(a.try_take().is_none());
        assert!(b.try_take().is_none());
        drop(first);
        assert_eq!(pool.free(), 1);
        assert!(a.try_take().is_some());
        drop(second);
    }

    #[test]
    fn a_freed_slot_goes_to_the_waiting_runner_holding_fewer() {
        let pool = SlotPool::new(3);
        let busy = pool.join();
        let quiet = pool.join();
        let mut held: Vec<_> = (0..3).map(|_| busy.try_take().unwrap()).collect();
        // The quiet space wants a slot and there is none.
        assert!(quiet.try_take().is_none());
        drop(held.pop());
        // The busy space holds 2 and the quiet one 0: the slot is the quiet one's.
        assert!(busy.try_take().is_none());
        let taken = quiet
            .try_take()
            .expect("the quiet space gets the freed slot");
        drop(taken);
        // Once the quiet space wants nothing, the busy one may take it.
        quiet.satisfied();
        assert!(busy.try_take().is_some());
    }

    #[tokio::test]
    async fn a_slot_handed_back_wakes_only_a_runner_that_wants_one() {
        use std::time::Duration;
        let pool = SlotPool::new(1);
        let a = pool.join();
        let b = pool.join();
        let mut b_waits = std::pin::pin!(b.freed());
        // Registers b's wait, as a runner's loop does.
        assert!(
            tokio::time::timeout(Duration::from_millis(10), &mut b_waits)
                .await
                .is_err()
        );
        // a takes the slot, finds no work and hands it back: b wants nothing.
        drop(a.try_take().unwrap());
        assert!(
            tokio::time::timeout(Duration::from_millis(50), &mut b_waits)
                .await
                .is_err(),
            "b was woken for a slot it never asked for"
        );
        // Once b has been refused a slot, a slot handed back wakes it.
        let held = a.try_take().unwrap();
        assert!(b.try_take().is_none());
        drop(held);
        tokio::time::timeout(Duration::from_millis(50), &mut b_waits)
            .await
            .expect("b wants a slot and is woken");
    }

    #[test]
    fn a_runner_that_leaves_gives_back_its_turn() {
        let pool = SlotPool::new(1);
        let a = pool.join();
        let b = pool.join();
        let slot = a.try_take().unwrap();
        assert!(b.try_take().is_none());
        drop(b);
        drop(slot);
        assert!(a.try_take().is_some(), "b no longer waits");
    }
}
