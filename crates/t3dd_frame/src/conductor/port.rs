//! The port of end of the conductor's lots (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md` §3.5, §3.7, §6): a
//! lock-free queue of fixed capacity, the flag « wake me » of each lot, and one slot of hook
//! per kind of lot, called on the worker before the lot is deposited.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};

use t3dd_collections::BoundedQueue;
use t3dd_tasks::{CompletionPort, RunInput, RunOutcome, RunReport};

use super::lot::{ImageInput, TrackLot};
use super::waiter::WakeHandle;

/// Fixed (format): the resource whose reload reserves the port of end anew for a new
/// `frame.tracks.limit`, as its declaration names it.
pub(crate) const COMPLETION_PORT: t3dd_settings::ReloadTarget =
    t3dd_settings::ReloadTarget::Resource("completion_port");

/// The kinds of lots the conductor launches.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum LotKind {
    /// The steps of a track.
    Step,
    /// The service point of a track.
    Service,
    /// An image of an output stage.
    Image,
}

// Every kind at its rank, the order of their slots: the steps, the service and the image.
t3dd_base::define_choice_table!(LotKind {
    Step,
    Service,
    Image
});

impl LotKind {
    /// The kinds of lots a track runs, the steps and the service: those ranked before the
    /// image, the kind of a stage. A track's counts of lots are kept by them.
    pub const TRACK_KINDS: usize = LotKind::Image.rank();
}

t3dd_base::define_flags! {
    /// A set of kinds of lots, one bit a kind: those whose return would wake a sleep of the
    /// conductor (`FrameConductor::wakes_awaited`), which each port of end is given before the
    /// conductor sleeps, and filters the returns by (`002-architecture-conducteur-et-lots.md` A9.17).
    #[derive(Clone, Copy, PartialEq, Eq, Hash)]
    pub struct LotKinds(pub(crate) u8) of LotKind;
}

impl core::fmt::Debug for LotKinds {
    /// The kinds it holds, by name.
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_set().entries(self.members()).finish()
    }
}

/// The hook of end of a run: called by the port on the worker that ends the run, before the
/// input is deposited, when the run did not end `Done`
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/003-graphe-d-un-pas.md` §3.7). The step lot's
/// closes a step its world is still in (`World::abandon_step`); written by frame-L3.
pub type RunEndHook = fn(input: &mut dyn RunInput, outcome: &RunOutcome);

/// A port of end replaced by another, kept until its lots in flight came back.
pub(crate) struct RetiredPort {
    /// The port replaced.
    pub(crate) port: std::sync::Arc<FrameCompletionPort>,
    /// Its registration in the scheduler.
    pub(crate) id: t3dd_tasks::PortId,
    /// Its lots still in flight.
    pub(crate) flight: usize,
    /// Unregistered, its lots all back: it waits for the next lot of service of the main track,
    /// whose node S6 drops it, never the thread of the conductor.
    pub(crate) released: bool,
}

/// A lot that came back: its input, its report, how it ended.
pub(crate) struct Returned {
    pub(crate) input: Box<dyn RunInput>,
    pub(crate) report: RunReport,
    pub(crate) outcome: RunOutcome,
}

/// The port of end of the conductor's lots: registered once, at the start of the conductor,
/// and shared by the scheduler. `finish` runs on a worker, never on the conductor: it calls
/// the hook of the lot's kind if the run did not end `Done`, deposits the lot in a queue
/// without lock, and wakes the conductor only when the lot asked it.
pub struct FrameCompletionPort {
    returned: BoundedQueue<Returned>,
    wake: WakeHandle,
    hooks: [OnceLock<RunEndHook>; LotKind::ALL.len()],
    wake_on_return: AtomicU8,
    lost: AtomicU64,
}

impl FrameCompletionPort {
    /// A port for `capacity` lots in flight at most, which wakes through `wake`. The
    /// conductor never has more lots in flight than this.
    pub(crate) fn new(capacity: core::num::NonZeroUsize, wake: WakeHandle) -> Self {
        Self {
            returned: BoundedQueue::new(capacity),
            wake,
            hooks: [const { OnceLock::new() }; LotKind::ALL.len()],
            wake_on_return: AtomicU8::new(0),
            lost: AtomicU64::new(0),
        }
    }

    /// A port for `capacity` lots that takes the place of `before`: the hooks placed there
    /// are placed here too.
    pub(crate) fn with_hooks_of(
        capacity: core::num::NonZeroUsize,
        wake: WakeHandle,
        before: &FrameCompletionPort,
    ) -> Self {
        let port = Self::new(capacity, wake);
        port.take_hooks_of(before);
        port
    }

    /// Places here each hook placed in `before`, the port this one takes the place of: a port
    /// made off the conductor's thread takes them as it takes that place. No allocation.
    pub(crate) fn take_hooks_of(&self, before: &FrameCompletionPort) {
        for (slot, hook) in self.hooks.iter().zip(&before.hooks) {
            if let Some(hook) = hook.get() {
                let _ = slot.set(*hook);
            }
        }
    }

    /// Places the hook of `kind`; once only: `false` when one is already placed.
    pub(crate) fn set_hook(&self, kind: LotKind, hook: RunEndHook) -> bool {
        self.hooks
            .get(kind.rank())
            .is_some_and(|slot| slot.set(hook).is_ok())
    }

    /// The next lot that came back.
    #[inline]
    pub(crate) fn take(&self) -> Option<Returned> {
        self.returned.pop()
    }

    /// The lots waiting in the queue.
    #[inline]
    pub(crate) fn waiting(&self) -> usize {
        self.returned.len()
    }

    /// Whether a lot waits in the queue.
    #[inline]
    pub(crate) fn has_returned(&self) -> bool {
        !self.returned.is_empty()
    }

    /// The kinds of lots whose return wakes the conductor, whatever each asked at launch
    /// (`LotKinds`, `002-architecture-conducteur-et-lots.md` A9.17): posed before the conductor sleeps when a lot in
    /// flight of that kind would change what it does before its deadline (a late lot, a lot
    /// another waits on, an image of a stage due again). The conductor poses it, then looks at
    /// the queue once more; a lot deposits, then reads it: one of the two sees the other.
    #[inline]
    pub(crate) fn set_wake_on_return(&self, kinds: LotKinds) {
        // The conductor alone writes the word and reads back its own last store; a value that
        // is already there was stored `SeqCst`, before the next look at the queue in that order.
        if self.wake_on_return.load(Ordering::Relaxed) != kinds.0 {
            self.wake_on_return.store(kinds.0, Ordering::SeqCst);
        }
    }

    /// The lots the queue holds at most.
    pub(crate) fn capacity(&self) -> usize {
        self.returned.capacity()
    }

    /// Lots that found the queue full: none, by construction (the conductor keeps fewer lots
    /// in flight than its capacity); counted so that a test would see it.
    pub fn lost(&self) -> u64 {
        self.lost.load(Ordering::Relaxed)
    }
}

/// The kind of a lot and whether it asked to wake the conductor, read in its input.
fn header(input: &mut dyn RunInput) -> (Option<LotKind>, bool) {
    let any = input.as_any_mut();
    if let Some(lot) = any.downcast_mut::<TrackLot>() {
        return (Some(lot.kind()), lot.notify());
    }
    if let Some(image) = any.downcast_mut::<ImageInput>() {
        return (Some(LotKind::Image), image.notify());
    }
    (None, true)
}

impl CompletionPort for FrameCompletionPort {
    fn finish(&self, mut input: Box<dyn RunInput>, report: &RunReport, outcome: RunOutcome) {
        let (kind, notify) = header(&mut *input);
        if outcome != RunOutcome::Done
            && let Some(hook) = kind.and_then(|kind| self.hooks.get(kind.rank())?.get())
        {
            hook(&mut *input, &outcome);
        }
        if self
            .returned
            .push(Returned {
                input,
                report: *report,
                outcome,
            })
            .is_err()
        {
            self.lost.fetch_add(1, Ordering::Relaxed);
        }
        let kinds = LotKinds(self.wake_on_return.load(Ordering::SeqCst));
        if wakes(kind, notify, kinds) {
            self.wake.wake();
        }
    }
}

/// Whether a lot of `kind` that comes back wakes the conductor: it asked to at its launch
/// (`notify`), or its kind is among `kinds`, those the conductor awaits; a lot of no kind
/// known always does.
#[inline]
fn wakes(kind: Option<LotKind>, notify: bool, kinds: LotKinds) -> bool {
    notify || kind.is_none_or(|kind| kinds.contains(kind))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;

    use t3dd_settings::PublishedCopies;

    use super::*;
    use crate::conductor::output::OutputId;

    /// The filter of the returns (`002-architecture-conducteur-et-lots.md` A9.17): a lot that did not ask to wake the
    /// conductor wakes it only when its kind is awaited.
    #[test]
    fn a_return_wakes_only_when_asked_or_awaited() {
        let images = LotKinds::NONE.with(LotKind::Image);
        assert!(!wakes(Some(LotKind::Step), false, images));
        assert!(!wakes(Some(LotKind::Service), false, images));
        assert!(wakes(Some(LotKind::Image), false, images));
        assert!(wakes(Some(LotKind::Step), true, images));
        assert!(wakes(None, false, LotKinds::NONE));
        for kind in LotKind::ALL {
            assert!(wakes(Some(kind), false, LotKinds::ALL));
            assert!(!wakes(Some(kind), false, LotKinds::NONE));
        }
        assert_eq!(format!("{images:?}"), "{Image}");
        assert_eq!(format!("{:?}", LotKinds::ALL), "{Step, Service, Image}");
    }

    /// The port wakes the conductor by the kinds it was last given: an image that did not ask
    /// to wake it wakes it only while images are awaited, whether the kinds were posed again
    /// unchanged or changed: a pose that writes nothing when the value holds keeps the last one
    /// written.
    #[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
    #[test]
    fn the_port_wakes_by_the_kinds_it_was_given() {
        let woken = Arc::new(AtomicBool::new(false));
        let Some(capacity) = core::num::NonZeroUsize::new(8) else {
            panic!("a capacity");
        };
        let port =
            FrameCompletionPort::new(capacity, WakeHandle::of_flagged_thread(Arc::clone(&woken)));
        let images = LotKinds::NONE.with(LotKind::Image);
        let steps = LotKinds::NONE.with(LotKind::Step);
        // Each pose, and whether an image that did not ask to wake the conductor wakes it.
        for (kinds, wakes) in [
            (LotKinds::NONE, false),
            (images, true),
            (images, true),
            (steps, false),
            (steps, false),
            (images, true),
        ] {
            port.set_wake_on_return(kinds);
            let account = t3dd_alloc::declare_account("test.frame.port")
                .unwrap_or_else(|_| panic!("an account"));
            let room = (1, 0, (account, 0));
            let mut input = ImageInput::new(OutputId(0), PublishedCopies::default(), 1, room);
            input.prepare(false);
            port.finish(Box::new(input), &RunReport::default(), RunOutcome::Done);
            assert_eq!(woken.swap(false, Ordering::SeqCst), wakes, "{kinds:?}");
        }
        assert_eq!(port.lost(), 0);
    }

    /// An input that counts its drops, marked so that it is known when it comes back.
    struct Marked {
        mark: u64,
        dropped: Arc<AtomicU64>,
    }

    impl RunInput for Marked {
        fn as_any_mut(&mut self) -> &mut dyn core::any::Any {
            self
        }

        fn step_mark(&self) -> u64 {
            self.mark
        }
    }

    impl Drop for Marked {
        fn drop(&mut self) {
            self.dropped.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// A lot that finds the queue full is counted lost and dropped at once; the one before
    /// stays in the queue, the only one taken.
    #[test]
    fn a_lot_that_finds_the_queue_full_is_counted_and_dropped() {
        let Some(capacity) = core::num::NonZeroUsize::new(1) else {
            panic!("a capacity");
        };
        let port = FrameCompletionPort::new(capacity, WakeHandle::of_current_thread());
        let dropped = Arc::new(AtomicU64::new(0));
        for mark in [1, 2] {
            let input = Marked {
                mark,
                dropped: Arc::clone(&dropped),
            };
            port.finish(Box::new(input), &RunReport::default(), RunOutcome::Done);
        }
        assert_eq!(port.lost(), 1);
        assert_eq!(dropped.load(Ordering::Relaxed), 1, "the second is dropped");
        assert_eq!(port.waiting(), 1);
        let first = port.take().map(|returned| returned.input.step_mark());
        assert_eq!(first, Some(1), "the first is kept");
        assert!(port.take().is_none());
        assert_eq!(dropped.load(Ordering::Relaxed), 2);
    }
}
