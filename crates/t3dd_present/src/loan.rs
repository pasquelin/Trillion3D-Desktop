//! The case of the loan of the surface of one window (`docs/design/presentation.md` §3.6, §3.7):
//! the surface moves from its thread of presentation to the main thread and back, never shared.
//!
//! A word of state, changed only by an atomic exchange (`AcqRel`, read in `Acquire`): `none`,
//! `home` (on the thread of presentation), `lent` (on the main thread, for a creation or a resize
//! of its layer), `returned` (back in the case, not taken yet), `to_destroy` (the main thread
//! destroys it), `orphan` (its thread ended during a loan: the main thread destroys it instead
//! of giving it back). The surface itself lies in a queue of one place, which the word orders. A
//! new thread makes a surface only once the word says `none`, which it takes by an exchange: two
//! surfaces never live on one window. Who gives the case back to `none` wakes the thread that
//! waits on it (`SeqCst` with its look, so that a wake is never lost).

use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::thread::Thread;

use t3dd_collections::BoundedQueue;
use t3dd_gpu::GpuSurface;
use t3dd_platform::WindowId;

use crate::stage::{pack, unpack};

/// The state of a case of loan.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
pub enum LoanState {
    /// No surface on the window.
    None,
    /// The surface is on its thread of presentation.
    Home,
    /// The surface is on the main thread, for what the case asks.
    Lent,
    /// The main thread put the surface back; its thread has not taken it yet.
    Returned,
    /// The surface is in the case for the main thread to destroy.
    ToDestroy,
    /// Its thread ended during a loan: the main thread destroys the surface it holds.
    Orphan,
}

t3dd_base::define_choice_table!(pub(crate) LoanState {
    None,
    Home,
    Lent,
    Returned,
    ToDestroy,
    Orphan
} read);

impl LoanState {
    /// The state of number `number`.
    fn of(number: u8) -> Self {
        Self::from_rank(usize::from(number)).unwrap_or(Self::None)
    }
}

/// What a loan asks of the main thread, by its rank in the case.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum LoanAsk {
    /// Make the surface, the case empty.
    Create,
    /// Set the size of its layer to the size the case holds.
    Resize,
}

t3dd_base::define_choice_table!(pub(crate) LoanAsk { Create, Resize } read);

/// Who waits on a case for it to say `none`: one place per side, at its rank.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Waiter {
    /// A new thread of presentation, before it asks a creation.
    Presenter,
    /// The main thread, closing the window.
    Closer,
}

t3dd_base::define_choice_table!(pub(crate) Waiter { Presenter, Closer });

/// Fixed (structure): the one place of the surface in its case.
const ONE: NonZeroUsize = NonZeroUsize::MIN;

/// The case of the loan of the surface of one window: shared by its thread of presentation, the
/// main thread and the module.
#[derive(Debug)]
pub struct SurfaceLoan {
    window: WindowId,
    state: AtomicU8,
    ask: AtomicU8,
    /// The size asked by a resize, width high.
    extent: AtomicU64,
    surface: BoundedQueue<GpuSurface>,
    /// The threads that wait for the case to say `none`, one place per side: a new thread of
    /// presentation (`Waiter::Presenter`), and the main thread closing the window
    /// (`Waiter::Closer`); both may wait at once.
    waiters: [BoundedQueue<Thread>; Waiter::ALL.len()],
    /// Whether the main thread wants the surface back for good: the window closes, or the system
    /// takes its surface.
    wanted_back: AtomicBool,
    /// Whether the last creation the main thread made failed.
    failed: AtomicBool,
    /// The threads its surfaces ended on, for the tests.
    #[cfg(test)]
    ended_on: std::sync::Mutex<Vec<std::thread::ThreadId>>,
}

impl SurfaceLoan {
    /// The case of `window`, without a surface.
    pub fn new(window: WindowId) -> Self {
        Self {
            window,
            state: AtomicU8::new(LoanState::None.rank() as u8),
            ask: AtomicU8::new(LoanAsk::Create.rank() as u8),
            extent: AtomicU64::new(0),
            surface: BoundedQueue::new(ONE),
            waiters: [BoundedQueue::new(ONE), BoundedQueue::new(ONE)],
            wanted_back: AtomicBool::new(false),
            failed: AtomicBool::new(false),
            #[cfg(test)]
            ended_on: std::sync::Mutex::new(Vec::new()),
        }
    }

    /// Its window.
    pub fn window(&self) -> WindowId {
        self.window
    }

    /// Its state now.
    pub fn state(&self) -> LoanState {
        LoanState::of(self.state.load(Ordering::Acquire))
    }

    /// Changes the state from `from` to `to`: whether it held `from`.
    fn exchange(&self, from: LoanState, to: LoanState) -> Result<(), LoanState> {
        self.state
            .compare_exchange(
                from.rank() as u8,
                to.rank() as u8,
                Ordering::AcqRel,
                Ordering::Acquire,
            )
            .map(drop)
            .map_err(LoanState::of)
    }

    /// Writes `to`, the state `none` waking the thread that waits on the case.
    fn set(&self, to: LoanState) {
        self.state.store(to.rank() as u8, Ordering::SeqCst);
        if to == LoanState::None {
            self.wake_waiters();
        }
    }

    /// Wakes every thread that waits on the case.
    fn wake_waiters(&self) {
        for waiters in &self.waiters {
            if let Some(waiter) = waiters.pop() {
                waiter.unpark();
            }
        }
    }

    // --- the thread of presentation ---

    /// Asks the main thread to make the surface: only on a case that says `none`, which it takes.
    /// Whether it took it.
    pub fn ask_create(&self) -> bool {
        self.failed.store(false, Ordering::Relaxed);
        self.ask
            .store(LoanAsk::Create.rank() as u8, Ordering::Relaxed);
        self.exchange(LoanState::None, LoanState::Lent).is_ok()
    }

    /// Takes the case to make the surface on this thread (`SurfaceThread::Presenter`): only on a
    /// case that says `none`, which it takes by an exchange to `home`. Whether it took it.
    pub fn take_home(&self) -> bool {
        self.failed.store(false, Ordering::Relaxed);
        self.exchange(LoanState::None, LoanState::Home).is_ok()
    }

    /// Ends the surface `surface` the thread of presentation holds, on this thread
    /// (`SurfaceThread::Presenter`), then gives the case back to `none`, waking whoever waits on
    /// it.
    pub fn end_home(&self, surface: Option<GpuSurface>) {
        self.end(surface);
        if self.state() == LoanState::Home {
            self.set(LoanState::None);
        }
    }

    /// Lends `surface` to the main thread for the size `extent` of its layer.
    pub fn lend_for_resize(&self, surface: GpuSurface, extent: [u32; crate::PAIR]) {
        self.ask
            .store(LoanAsk::Resize.rank() as u8, Ordering::Relaxed);
        self.extent.store(pack(extent), Ordering::Relaxed);
        // The case holds no surface while the thread holds it: the push holds.
        let _ = self.surface.push(surface);
        self.set(LoanState::Lent);
    }

    /// Takes the surface the main thread returned; `None` while it is lent, or when the creation
    /// failed (`creation_failed` then says so).
    pub fn take_back(&self) -> Option<GpuSurface> {
        if self.state() != LoanState::Returned {
            return None;
        }
        let surface = self.surface.pop();
        let next = if surface.is_some() {
            LoanState::Home
        } else {
            LoanState::None
        };
        // Only the thread changes `returned`: the exchange holds.
        if self.exchange(LoanState::Returned, next).is_err() {
            return None;
        }
        if next == LoanState::None {
            self.set(LoanState::None);
        }
        surface
    }

    /// Whether the last creation the main thread made failed.
    pub fn creation_failed(&self) -> bool {
        self.failed.load(Ordering::Relaxed)
    }

    /// Whether the main thread wants the surface back for good.
    pub fn wanted_back(&self) -> bool {
        self.wanted_back.load(Ordering::SeqCst)
    }

    /// The thread of presentation ends, whatever the cause: its surface, at home, goes to the
    /// main thread to destroy; lent, the case says `orphan`; returned, `to_destroy`. Whether the
    /// main thread has something to do.
    pub fn give_up(&self, home: Option<GpuSurface>) -> bool {
        let given = self.give_up_inner(home);
        // The main thread may wait on the case to close the window: woken by the deposit.
        if given {
            self.wake_waiters();
        }
        given
    }

    /// `give_up`, without the wake.
    fn give_up_inner(&self, home: Option<GpuSurface>) -> bool {
        if let Some(surface) = home {
            let _ = self.surface.push(surface);
            self.set(LoanState::ToDestroy);
            return true;
        }
        match self.state() {
            LoanState::Lent => self.exchange(LoanState::Lent, LoanState::Orphan).is_ok(),
            LoanState::Returned => {
                if self.surface.is_empty() {
                    self.set(LoanState::None);
                    false
                } else {
                    self.exchange(LoanState::Returned, LoanState::ToDestroy)
                        .is_ok()
                }
            }
            LoanState::Home => {
                // Home without a surface in hand: nothing made yet.
                self.set(LoanState::None);
                false
            }
            LoanState::None | LoanState::ToDestroy | LoanState::Orphan => false,
        }
    }

    /// Waits on `thread`, of the side `side`, until the case says `none`: writes the thread in
    /// the place of its side, then reads the case again (`SeqCst`): either it sees `none`, or
    /// whoever writes `none` sees the thread. The other side's place is never touched: both may
    /// wait at once. Whether the case says `none` now.
    pub fn wait_with(&self, side: Waiter, thread: Thread) -> bool {
        let place = &self.waiters[side.rank()];
        let _ = place.pop();
        let _ = place.push(thread);
        if self.state.load(Ordering::SeqCst) == LoanState::None.rank() as u8 {
            let _ = place.pop();
            return true;
        }
        false
    }

    // --- the main thread ---

    /// What the case asks of a surface lent.
    pub(crate) fn ask(&self) -> LoanAsk {
        LoanAsk::from_rank(usize::from(self.ask.load(Ordering::Relaxed))).unwrap_or(LoanAsk::Create)
    }

    /// The size a resize asks.
    pub(crate) fn asked_extent(&self) -> [u32; crate::PAIR] {
        unpack(self.extent.load(Ordering::Relaxed))
    }

    /// Takes the surface lent, on the main thread; in the tests, a surface given up too.
    pub(crate) fn take_lent(&self) -> Option<GpuSurface> {
        self.surface.pop()
    }

    /// Gives `surface` back after the call lent, or, `None`, says the creation failed. A case
    /// marked `orphan` meanwhile gets the surface destroyed here instead, and says `none`.
    pub(crate) fn give_back(&self, surface: Option<GpuSurface>) {
        let failed = surface.is_none();
        self.failed.store(failed, Ordering::Relaxed);
        if let Some(surface) = surface {
            let _ = self.surface.push(surface);
        }
        if self.exchange(LoanState::Lent, LoanState::Returned).is_err() {
            // Orphan: its thread ended; the surface goes here, on the main thread.
            self.end(self.surface.pop());
            self.set(LoanState::None);
        }
    }

    /// Destroys a surface the case holds for the main thread (`to_destroy`, `orphan`), on the main
    /// thread: whether the case went back to `none` (an orphan without a surface too).
    pub(crate) fn destroy_held(&self) -> bool {
        match self.state() {
            LoanState::ToDestroy => {
                self.end(self.surface.pop());
                self.set(LoanState::None);
                true
            }
            LoanState::Orphan => {
                // The calls of the main thread run one after the other, this look first: an
                // orphan holds the surface of a resize, or none for a creation never served.
                // Either way the case goes back to `none`, so that no one waits on it for ever.
                self.end(self.surface.pop());
                self.set(LoanState::None);
                true
            }
            _ => false,
        }
    }

    /// Ends `surface`, on the calling thread: the main thread, or under
    /// `SurfaceThread::Presenter` the thread of presentation.
    fn end(&self, surface: Option<GpuSurface>) {
        if let Some(surface) = surface {
            #[cfg(test)]
            self.ended_on
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push(std::thread::current().id());
            drop(surface);
        }
    }

    /// The threads the surfaces of the case ended on, for the tests.
    #[cfg(test)]
    pub(crate) fn ended_on(&self) -> Vec<std::thread::ThreadId> {
        self.ended_on
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// Asks the surface back for good: its thread deposits it at its next turn.
    pub(crate) fn want_back(&self) {
        self.wanted_back.store(true, Ordering::SeqCst);
    }

    /// The system gave the surface of the window back: a surface may be made again.
    pub(crate) fn restore(&self) {
        self.wanted_back.store(false, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use core::num::NonZeroU32;

    use t3dd_base::RawHandle;

    use super::*;

    fn case() -> SurfaceLoan {
        SurfaceLoan::new(WindowId::from_raw(RawHandle::new(0, NonZeroU32::MIN)))
    }

    /// A creation asked takes the case once: a second asker finds it taken, and only the case
    /// given back to `none` lets another ask. Fault seen failing: `ask_create` that writes `lent`
    /// without the exchange (two creations on one window).
    #[test]
    fn a_case_is_taken_once_for_a_creation() {
        let loan = case();
        assert!(loan.ask_create());
        assert!(!loan.ask_create(), "the case is taken");
        loan.give_back(None);
        assert_eq!(loan.state(), LoanState::Returned);
        assert!(loan.take_back().is_none());
        assert!(loan.creation_failed());
        assert_eq!(loan.state(), LoanState::None);
        assert!(loan.ask_create(), "a case back to none is taken again");
    }

    /// Fixed (test): the threads that race for one case.
    const RACERS: usize = 8;

    /// Many threads ask a creation of one case at once, as a new thread of presentation and an
    /// older one could: exactly one takes it. Fault seen failing: `ask_create` that writes `lent`
    /// without the exchange from `none` (each racer takes it: two surfaces on one window).
    #[test]
    fn a_creation_raced_by_many_threads_is_taken_once() {
        let loan = case();
        let start = std::sync::Barrier::new(RACERS);
        let taken = std::thread::scope(|scope| {
            let racers: Vec<_> = (0..RACERS)
                .map(|_| {
                    scope.spawn(|| {
                        start.wait();
                        loan.ask_create()
                    })
                })
                .collect();
            racers
                .into_iter()
                .map(|racer| racer.join().unwrap_or(false))
                .filter(|took| *took)
                .count()
        });
        assert_eq!(taken, 1, "one racer took the case");
    }

    /// A thread that ends during a creation leaves the case `orphan`; the main thread, finishing
    /// its call, ends the surface instead of giving it back. Fault seen failing: `give_up` that
    /// leaves a lent case `lent`.
    #[test]
    fn an_orphan_creation_ends_on_the_main_thread() {
        let loan = case();
        assert!(loan.ask_create());
        assert!(loan.give_up(None));
        assert_eq!(loan.state(), LoanState::Orphan);
        loan.give_back(None);
        assert_eq!(loan.state(), LoanState::None);
    }

    /// A creation asked, then its thread ended before the main thread served it: the case says
    /// `orphan` without a surface; the main thread's next look gives it back to `none`, so that a
    /// closing window never waits on it. Fault seen failing: `destroy_held` that leaves an orphan
    /// without a surface as it is (the close of the window waits for ever).
    #[test]
    fn an_orphan_creation_never_served_goes_back_to_none() {
        let loan = case();
        assert!(loan.ask_create());
        assert!(loan.give_up(None));
        assert_eq!(loan.state(), LoanState::Orphan);
        assert!(loan.destroy_held(), "back to none, said");
        assert!(loan.ended_on().is_empty(), "no surface to end");
        assert_eq!(loan.state(), LoanState::None);
    }

    /// The thread of presentation and the main thread wait on one case at once: the case back to
    /// `none` wakes both. Fault seen failing: one place for both (the second wait evicts the
    /// first, whose thread is never woken).
    #[test]
    fn both_sides_waiting_are_woken() {
        let loan = case();
        assert!(loan.ask_create());
        assert!(loan.give_up(None));
        let (presenter, closer) = (std::thread::current(), std::thread::current());
        assert!(!loan.wait_with(Waiter::Presenter, presenter));
        assert!(!loan.wait_with(Waiter::Closer, closer));
        assert!(loan.waiters.iter().all(|place| !place.is_empty()));
        let _ = loan.destroy_held();
        assert!(
            loan.waiters.iter().all(BoundedQueue::is_empty),
            "both woken"
        );
    }
}
